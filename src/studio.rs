//! The editor's window: what is selected and shown of the project, and its panels.

mod clips;
mod commands;
mod control;
mod files;
mod gesture;
mod goods;
mod graph;
mod inspector;
mod label;
mod lanes;
mod library;
mod media;
mod picker;
mod player;
mod timeline;
mod toolbar;
mod typing;
mod viewer;

pub use commands::bind_keys;

use crate::{
    config::{INSPECTOR_WIDTH, LIBRARY_WIDTH, PANEL_LIMITS, TIMELINE_HEIGHT},
    engine::Answers,
    project::{Field, Project},
};
use files::Export;
use gesture::Gesture;
use gpui_kit::{
    AppContext, Bounds, Context, Entity, FocusHandle, FontFeatureTag, FontFeatures,
    InteractiveElement, IntoElement, MouseDownEvent, ParentElement, Pixels, Point, Render, Styled,
    Subscription, Window,
    component::{
        ActiveTheme, WindowExt,
        input::{InputEvent, InputState},
        notification::Notification,
        resizable::{h_resizable, resizable_panel, v_resizable},
        v_flex,
    },
    div,
};
use label::label;
use library::Shelf;
use picker::Picker;
use player::{Engine, Player, boot};
use std::{
    fmt::Display,
    path::{Path, PathBuf},
};
use typing::Editing;

/// What the inspector shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Selection {
    Project,
    Camera,
    Record(usize),
    Key(usize, usize),
}

/// The editor.
pub struct Studio {
    project: Project,
    path: Option<PathBuf>,
    /// The revision that is on the disk.
    saved: u32,
    player: Player,
    export: Option<Export>,
    selection: Selection,
    editing: Option<Editing>,
    input: Entity<InputState>,
    search: Entity<InputState>,
    picker: Picker,
    shelf: Shelf,
    /// Whether only the selected layer's clips and keys are listed.
    compact: bool,
    /// Where the pointer was pressed, and whether it has dragged something since.
    press: Point<Pixels>,
    dragging: bool,
    /// The inside of the window, the picture's part of it, and the timeline's.
    room: Bounds<Pixels>,
    stage: Bounds<Pixels>,
    track: Bounds<Pixels>,
    zoom: f32,
    scroll: Pixels,
    focus: FocusHandle,
    _subscriptions: [Subscription; 3],
}

impl Studio {
    /// The editor, with the project of a file if it is given one.
    pub fn new(file: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx));
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search all of ManimGX"));
        let subscriptions = [
            cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    this.commit(window, cx);
                }
            }),
            cx.subscribe_in(&search, window, |_, _, _: &InputEvent, _, cx| cx.notify()),
            cx.observe_self(Self::settle),
        ];
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let studio = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            let closes = studio.update(cx, |this, cx| this.may_close(window, cx));
            closes.unwrap_or(true)
        });
        let project = Project::default();
        let mut this = Self {
            saved: project.revision(),
            project,
            path: None,
            player: Player::new(Engine::Gone, 0.),
            export: None,
            selection: Selection::Project,
            editing: None,
            input,
            search,
            picker: Picker::new(window, cx),
            shelf: Shelf::Shapes,
            compact: false,
            press: Point::default(),
            dragging: false,
            room: Bounds::default(),
            stage: Bounds::default(),
            track: Bounds::default(),
            zoom: 1.,
            scroll: Pixels::ZERO,
            focus,
            _subscriptions: subscriptions,
        };
        this.start_engine(window, cx);
        if let Some(file) = file {
            this.open_file(file, window, cx);
        }
        this
    }

    /// Starts ManimGX, and listens to it for as long as it runs.
    fn start_engine(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match boot() {
            Ok((engine, answers)) => {
                self.player = Player::new(engine, self.player.time);
                Self::listen(answers, window, cx);
            }
            Err(error) => self.report(
                Notification::error(label(format_args!("ManimGX needs `uv` to run: {error}")))
                    .autohide(false),
                window,
                cx,
            ),
        }
        cx.notify();
    }

    fn listen(mut answers: Answers, window: &Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(next) = cx.background_spawn(async move { answers.next() }).await {
                answers = next;
                let heard = this.update_in(cx, |this, window, cx| {
                    this.player.answer(answers.view(), window);
                    cx.notify();
                });
                if heard.is_err() {
                    return;
                }
            }
            this.update(cx, |this, cx| {
                this.player.engine = Engine::Gone;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// After any change: lists the timeline again, and asks for the picture that is due.
    fn settle(&mut self, cx: &mut Context<Self>) {
        let path = self.path.as_deref().unwrap_or(Path::new("<scene>"));
        if self.player.catch_up(&self.project, path, self.dragging).is_err() {
            self.player.engine = Engine::Gone;
            cx.notify();
        }
        self.player.hear(&self.project, self.dragging);
    }

    fn report(&self, note: Notification, window: &mut Window, cx: &mut Context<Self>) {
        window.push_notification(note, cx);
    }

    // ── what is selected ──────────────────────────────────────────────────────

    fn select(&mut self, selection: Selection, cx: &mut Context<Self>) {
        self.selection = selection;
        cx.notify();
    }

    /// The record that is selected, or whose key is.
    const fn selected(&self) -> Option<usize> {
        match self.selection {
            Selection::Record(at) | Selection::Key(at, _) => Some(at),
            Selection::Project | Selection::Camera => None,
        }
    }

    /// The layer that is selected, or that what is selected acts on.
    fn selected_layer(&self) -> Option<usize> {
        self.project.layer_of(self.selected()?)
    }

    // ── edits ─────────────────────────────────────────────────────────────────

    /// Makes a change that is undone on its own.
    fn edit(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Project, f32)) {
        self.project.begin();
        change(&mut self.project, self.player.time);
        cx.notify();
    }

    fn write(&mut self, field: Field, value: impl Display, cx: &mut Context<Self>) {
        self.edit(cx, |project, time| project.write_field(field, time, value));
    }
}

impl Render for Studio {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.room.size = window.viewport_size();
        if self.player.is_playing() {
            self.player.tick(self.project.duration());
            cx.on_next_frame(window, |_, _, cx| cx.notify());
        }
        let side = |size| resizable_panel().size(size).size_range(PANEL_LIMITS[0]..PANEL_LIMITS[1]);
        let above = h_resizable("above")
            .child(side(LIBRARY_WIDTH).child(self.library(cx)))
            .child(resizable_panel().child(self.viewer(cx)))
            .child(side(INSPECTOR_WIDTH).child(self.inspector(cx)));
        let panels = v_resizable("panels")
            .child(resizable_panel().child(above))
            .child(resizable_panel().size(TIMELINE_HEIGHT).child(self.timeline(cx)));
        self.commands(v_flex(), cx)
            .id("studio")
            .key_context("Studio")
            .track_focus(&self.focus)
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .text_sm()
            .font_features(FontFeatures::new([(FontFeatureTag::expect_valid(*b"tnum"), 1)]))
            .capture_any_mouse_down(cx.listener(|this, event: &MouseDownEvent, _, _| {
                this.press = event.position;
            }))
            .capture_any_mouse_up(cx.listener(|this, _, _, cx| {
                if this.dragging {
                    this.dragging = false;
                    cx.notify();
                }
            }))
            .on_drag_move::<Gesture>(cx.listener(Self::drag))
            .on_drop(cx.listener(Self::drop_files))
            .child(self.title_bar(window, cx))
            .child(div().flex_1().min_h_0().child(panels))
            .child(self.status_bar(cx))
    }
}
