//! Pictures, drawings and sounds from the disk: dropped on the window, or chosen in a dialog.

use super::{Selection, Studio};
use crate::{
    catalog::{Entry, Param, Role, Type, find},
    config::{CLIP_LENGTH, MEDIA},
    project::{Field, HOLD, Project, Quoted},
};
use gpui_kit::{
    Context, ExternalPaths, PathPromptOptions, TaskExt, Window,
    component::notification::Notification,
};
use std::path::Path;

impl Studio {
    /// Adds what every dropped file holds.
    pub(super) fn drop_files(
        &mut self,
        files: &ExternalPaths,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        files.paths().iter().for_each(|path| self.import(path, window, cx));
    }

    /// Adds a layer or a sound made of a file, at the playhead.
    fn import(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = holder(path) else {
            let note = "Only pictures, SVG drawings and sounds can be added.";
            return self.report(Notification::info(note), window, cx);
        };
        let mut added = None;
        self.edit(cx, |project, time| added = place(project, entry, time, path));
        if let Some(at) = added {
            self.select(Selection::Record(at), cx);
        }
    }

    /// Asks for a file: for a field, or to add what it holds.
    pub(super) fn browse(
        &mut self,
        field: Option<Field>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let options = PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose a file".into()),
        };
        let paths = cx.prompt_for_paths(options);
        cx.spawn_in(window, async move |this, cx| {
            let Some(path) = paths.await??.into_iter().flatten().next() else { return Ok(()) };
            this.update_in(cx, |this, window, cx| match field {
                Some(field) => this.edit(cx, |project, time| point_to(project, field, time, &path)),
                None => this.import(&path, window, cx),
            })
        })
        .detach_and_log_err(cx);
    }
}

/// What a file is shown or played with, by the end of its name.
fn holder(path: &Path) -> Option<&'static Entry> {
    let end = path.extension()?;
    let (_, name) = MEDIA.iter().find(|(own, _)| end.eq_ignore_ascii_case(own))?;
    find(name)
}

/// The parameter of an entry that takes a file.
fn file_of(entry: &'static Entry) -> Option<&'static Param> {
    entry.params.iter().find(|param| param.kind == Type::File)
}

/// Whether an entry is nothing until it has a file.
pub(super) fn needs_file(entry: &'static Entry) -> bool {
    file_of(entry).is_some_and(|param| param.sample == HOLD)
}

/// Adds what shows or plays a file, at a time.
fn place(project: &mut Project, entry: &'static Entry, time: f32, path: &Path) -> Option<usize> {
    let end = if entry.role == Role::Mobject { project.duration() } else { time };
    let at = project.add(entry, None, time..end.max(time + CLIP_LENGTH))?;
    point_to(project, Field::Arg(at, file_of(entry)?), time, path);
    Some(at)
}

/// Gives a field the path of a file. A sound's rate is only for samples, so it goes.
fn point_to(project: &mut Project, field: Field, time: f32, path: &Path) {
    project.write_field(field, time, Quoted(&path.to_string_lossy()));
    let Field::Arg(at, _) = field else { return };
    let entry = project.record(at).and_then(|record| record.entry());
    let rate = entry.and_then(|entry| entry.params.iter().find(|param| param.name == "rate"));
    if let Some(rate) = rate {
        project.write_field(Field::Arg(at, rate), time, HOLD);
    }
}

#[cfg(test)]
mod tests {
    use super::{file_of, holder, place};
    use crate::{config::MEDIA, project::Project};
    use std::path::Path;

    #[test]
    fn every_kind_of_file_has_something_that_takes_it() {
        for (end, name) in MEDIA {
            let entry = holder(&Path::new("some").with_extension(end)).expect("an entry");
            assert_eq!(entry.name, *name);
            assert!(file_of(entry).is_some());
        }
        assert!(holder(Path::new("notes.txt")).is_none());
    }

    #[test]
    fn a_file_is_given_by_its_path_and_a_sound_without_a_rate() {
        let mut project = Project::default();
        for name in [r"C:\my files\new.svg", r"C:\my files\new.wav"] {
            let path = Path::new(name);
            let entry = holder(path).expect("an entry");
            place(&mut project, entry, 1.0, path).expect("a place");
            assert!(project.source().contains(&format!("r\"{name}\"")));
        }
        assert!(!project.source().contains("48000"));
    }
}
