//! Projects on the disk, and the videos made of them.

use super::{Selection, Studio, label::label};
use crate::{
    config::{RUNTIME, RUNTIME_FILE},
    engine::{Answer, Answers, Booting, Link, Ready},
    project::Project,
};
use gpui_kit::{
    AppContext, Context, PathPromptOptions, PromptLevel, TaskExt, Window,
    component::notification::Notification,
};
use std::{
    fs::{read_to_string, write},
    io::Result,
    path::{Path, PathBuf},
};

/// What to do once a project is safe.
type Then = fn(&mut Studio, &mut Window, &mut Context<Studio>);

/// A video being written, by an engine of its own so that the preview goes on.
pub(super) struct Export {
    pub progress: f32,
    stage: Stage,
}

/// The engine of an export: told what to write once it is ready, and then only listened to.
enum Stage {
    Booting(Link<Booting>, PathBuf),
    Writing(#[expect(dead_code, reason = "the engine ends when it is dropped")] Link<Ready>),
}

impl Studio {
    pub(super) const fn is_unsaved(&self) -> bool {
        self.saved != self.project.revision()
    }

    /// Whether the window may close now; if not, the user is asked first.
    pub(super) fn may_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let unsaved = self.is_unsaved();
        if unsaved {
            self.unless_unsaved(|_, _, cx| cx.quit(), window, cx);
        }
        !unsaved
    }

    /// Goes on when nothing would be lost, having asked if it would.
    pub(super) fn unless_unsaved(
        &mut self,
        then: Then,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.commit(window, cx);
        if !self.is_unsaved() {
            return then(self, window, cx);
        }
        let choices = ["Save", "Discard", "Cancel"];
        let detail = Some("They are lost if you do not.");
        let answer = window.prompt(PromptLevel::Warning, "Save the changes?", detail, &choices, cx);
        cx.spawn_in(window, async move |this, cx| {
            let choice = answer.await;
            this.update_in(cx, |this, window, cx| match choice {
                Ok(0) => this.save(then, window, cx),
                Ok(1) => then(this, window, cx),
                _ => {}
            })
        })
        .detach_and_log_err(cx);
    }

    /// Shows another project in the place of this one.
    fn show(&mut self, project: Project, path: Option<PathBuf>, cx: &mut Context<Self>) {
        self.project = project.after(self.project.revision());
        self.saved = self.project.revision();
        self.path = path;
        self.selection = Selection::Project;
        self.player.time = 0.;
        cx.notify();
    }

    pub(super) fn clear(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.show(Project::default(), None, cx);
    }

    pub(super) fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let options = PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open a project".into()),
        };
        let paths = cx.prompt_for_paths(options);
        cx.spawn_in(window, async move |this, cx| {
            let Some(path) = paths.await??.into_iter().flatten().next() else { return Ok(()) };
            this.update_in(cx, |this, window, cx| this.open_file(path, window, cx))
        })
        .detach_and_log_err(cx);
    }

    /// Opens a project; a file that is not one stays unopened.
    pub(super) fn open_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        match read_to_string(&path).map(|source| Project::parse(&source)) {
            Ok(Some(project)) => self.show(project, Some(path), cx),
            Ok(None) => {
                let note = "That scene was not made with Manim GUI: it has no `Timeline`.";
                self.report(Notification::error(note), window, cx);
            }
            Err(error) => self.report(Notification::error(label(error)), window, cx),
        }
    }

    pub(super) fn save(&mut self, then: Then, window: &mut Window, cx: &mut Context<Self>) {
        self.commit(window, cx);
        let Some(path) = &self.path else { return self.save_as(then, window, cx) };
        match save_to(path, self.project.source()) {
            Ok(()) => {
                self.saved = self.project.revision();
                then(self, window, cx);
            }
            Err(error) => self.report(
                Notification::error(label(format_args!("Not saved: {error}"))),
                window,
                cx,
            ),
        }
        cx.notify();
    }

    pub(super) fn save_as(&mut self, then: Then, window: &mut Window, cx: &mut Context<Self>) {
        let path = cx.prompt_for_new_path(self.folder(), Some("scene.py"));
        cx.spawn_in(window, async move |this, cx| {
            let Some(path) = path.await?? else { return Ok(()) };
            this.update_in(cx, |this, window, cx| {
                this.path = Some(path.with_extension("py"));
                this.save(then, window, cx);
            })
        })
        .detach_and_log_err(cx);
    }

    fn folder(&self) -> &Path {
        self.path.as_deref().and_then(Path::parent).unwrap_or(Path::new(""))
    }

    // ── export ────────────────────────────────────────────────────────────────

    /// Asks where the video goes, and writes it there.
    pub(super) fn export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit(window, cx);
        if self.export.is_some() {
            return;
        }
        let video = cx.prompt_for_new_path(self.folder(), Some("scene.mp4"));
        cx.spawn_in(window, async move |this, cx| {
            let Some(video) = video.await?? else { return Ok(()) };
            this.update_in(cx, |this, window, cx| this.export_to(video, window, cx))
        })
        .detach_and_log_err(cx);
    }

    pub(super) fn export_to(
        &mut self,
        video: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match Link::start() {
            Ok((link, answers)) => {
                let stage = Stage::Booting(link, video.with_extension("mp4"));
                self.export = Some(Export { progress: 0., stage });
                Self::follow(answers, window, cx);
            }
            Err(error) => self.report(Notification::error(label(error)), window, cx),
        }
        cx.notify();
    }

    fn follow(mut answers: Answers, window: &Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(next) = cx.background_spawn(async move { answers.next() }).await {
                answers = next;
                let goes_on = this.update_in(cx, |this, window, cx| {
                    let note = this.exported(answers.view());
                    let goes_on = note.is_none() && this.export.is_some();
                    if let Some(note) = note {
                        this.export = None;
                        this.report(note, window, cx);
                    }
                    cx.notify();
                    goes_on
                })?;
                if !goes_on {
                    break;
                }
            }
            this.update(cx, |this, cx| {
                this.export = None;
                cx.notify();
            })
        })
        .detach_and_log_err(cx);
    }

    /// Takes in an answer about the video; how it ended, if it has.
    fn exported(&mut self, answer: Answer<'_>) -> Option<Notification> {
        let path = self.path.as_deref().unwrap_or(Path::new("<scene>"));
        match answer {
            Answer::Ready(ready) => {
                let Export { stage, .. } = self.export.take()?;
                let Stage::Booting(link, video) = stage else { return None };
                let mut link = link.ready(ready);
                if let Err(error) = link.export(path, &video, self.project.source()) {
                    return Some(Notification::error(label(error)));
                }
                self.export = Some(Export { progress: 0., stage: Stage::Writing(link) });
                None
            }
            Answer::Progress(part) => {
                self.export.as_mut()?.progress = part;
                None
            }
            Answer::Exported(video) => {
                Some(Notification::success(label(format_args!("Exported to {video}"))))
            }
            Answer::Failed { line, message } => Some(Notification::error(label(format_args!(
                "Export failed at line {line}: {message}"
            )))),
            _ => None,
        }
    }
}

/// Writes a project, and beside it the runtime it imports, so that it renders by itself.
fn save_to(path: &Path, source: &str) -> Result<()> {
    write(path, source)?;
    write(path.with_file_name(RUNTIME_FILE), RUNTIME)
}
