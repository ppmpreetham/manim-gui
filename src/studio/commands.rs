//! What the editor can be told to do, by keys, menus and buttons alike.

use super::{Selection, Studio};
use crate::{
    config::SHORTEST,
    macros::chord,
    project::{Field, Number, Verb},
};
use gpui_kit::{
    Action, App, Context, Div, InteractiveElement, KeyBinding, KeyDownEvent, SharedString, actions,
    component::{Theme, ThemeMode},
};

actions!(
    studio,
    [
        New,
        Open,
        Save,
        SaveAs,
        Import,
        ExportVideo,
        CancelExport,
        Undo,
        Redo,
        Delete,
        Duplicate,
        Forward,
        Backward,
        Hide,
        TrimStart,
        TrimEnd,
        Play,
        Next,
        Previous,
        NextKey,
        PreviousKey,
        First,
        Last,
        Find,
        Compact,
        ZoomIn,
        ZoomOut,
        ZoomFit,
        Appearance,
        Restart,
        Mute,
    ]
);

/// What a menu does to a field.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = studio, no_json)]
pub(super) enum Edit {
    Write(Field, SharedString),
    /// Edits its source as it is written.
    Source(Field),
    Key(Field),
    Reset(Field),
}

/// The keys of the commands. Those that type something are off while an input has the focus.
pub fn bind_keys(cx: &mut App) {
    const HERE: Option<&str> = Some("Studio && !Input");
    const ANY: Option<&str> = Some("Studio");
    cx.bind_keys([
        KeyBinding::new(chord!("n"), New, ANY),
        KeyBinding::new(chord!("o"), Open, ANY),
        KeyBinding::new(chord!("s"), Save, ANY),
        KeyBinding::new(chord!("shift-s"), SaveAs, ANY),
        KeyBinding::new(chord!("i"), Import, ANY),
        KeyBinding::new(chord!("m"), ExportVideo, ANY),
        KeyBinding::new(chord!("f"), Find, ANY),
        KeyBinding::new(chord!("z"), Undo, HERE),
        KeyBinding::new(chord!("shift-z"), Redo, HERE),
        KeyBinding::new(chord!("y"), Redo, HERE),
        KeyBinding::new(chord!("d"), Duplicate, HERE),
        KeyBinding::new(chord!("]"), Forward, HERE),
        KeyBinding::new(chord!("["), Backward, HERE),
        KeyBinding::new("delete", Delete, HERE),
        KeyBinding::new("backspace", Delete, HERE),
        KeyBinding::new("h", Hide, HERE),
        KeyBinding::new("[", TrimStart, HERE),
        KeyBinding::new("]", TrimEnd, HERE),
        KeyBinding::new("space", Play, HERE),
        KeyBinding::new("right", Next, HERE),
        KeyBinding::new("left", Previous, HERE),
        KeyBinding::new("k", NextKey, HERE),
        KeyBinding::new("j", PreviousKey, HERE),
        KeyBinding::new("home", First, HERE),
        KeyBinding::new("end", Last, HERE),
        KeyBinding::new("u", Compact, HERE),
        KeyBinding::new("=", ZoomIn, HERE),
        KeyBinding::new("-", ZoomOut, HERE),
        KeyBinding::new("\\", ZoomFit, HERE),
    ]);
}

impl Studio {
    /// Gives an element everything the editor can be told to do.
    pub(super) fn commands(&self, root: Div, cx: &Context<Self>) -> Div {
        self.edits(root, cx)
            .on_action(cx.listener(|this, _: &New, window, cx| {
                this.unless_unsaved(Self::clear, window, cx);
            }))
            .on_action(cx.listener(|this, _: &Open, window, cx| {
                this.unless_unsaved(Self::open, window, cx);
            }))
            .on_action(
                cx.listener(|this, _: &Save, window, cx| this.save(|_, _, _| {}, window, cx)),
            )
            .on_action(cx.listener(|this, _: &SaveAs, window, cx| {
                this.save_as(|_, _, _| {}, window, cx);
            }))
            .on_action(cx.listener(|this, _: &Import, window, cx| this.browse(None, window, cx)))
            .on_action(cx.listener(|this, _: &ExportVideo, window, cx| this.export(window, cx)))
            .on_action(cx.listener(|this, _: &CancelExport, _, cx| {
                this.export = None;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Restart, window, cx| this.start_engine(window, cx)))
            .on_action(cx.listener(|this, _: &Find, window, cx| {
                this.search.update(cx, |search, cx| search.focus(window, cx));
            }))
            .on_action(cx.listener(|_, _: &Appearance, window, cx| {
                let dark = Theme::global(cx).is_dark();
                Theme::change(
                    if dark { ThemeMode::Light } else { ThemeMode::Dark },
                    Some(window),
                    cx,
                );
            }))
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" && this.editing.take().is_some() {
                    this.focus.focus(window, cx);
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &Compact, _, cx| {
                this.compact = !this.compact;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ZoomIn, _, cx| this.zoom_by(1.5, None, cx)))
            .on_action(cx.listener(|this, _: &ZoomOut, _, cx| this.zoom_by(1. / 1.5, None, cx)))
            .on_action(cx.listener(|this, _: &ZoomFit, _, cx| this.zoom_by(0., None, cx)))
    }

    /// What changes the project, or where in it the playhead is.
    fn edits(&self, root: Div, cx: &Context<Self>) -> Div {
        root.on_action(cx.listener(|this, _: &Undo, _, cx| this.turn(true, cx)))
            .on_action(cx.listener(|this, _: &Redo, _, cx| this.turn(false, cx)))
            .on_action(cx.listener(|this, _: &Delete, _, cx| this.delete(cx)))
            .on_action(cx.listener(|this, _: &Duplicate, _, cx| this.duplicate(cx)))
            .on_action(cx.listener(|this, _: &Forward, _, cx| this.reorder(true, cx)))
            .on_action(cx.listener(|this, _: &Backward, _, cx| this.reorder(false, cx)))
            .on_action(cx.listener(|this, _: &Hide, _, cx| {
                if let Some(at) = this.selected() {
                    this.toggle(at, "hidden", cx);
                }
            }))
            .on_action(cx.listener(|this, _: &TrimStart, _, cx| this.trim(Field::Start, cx)))
            .on_action(cx.listener(|this, _: &TrimEnd, _, cx| this.trim(Field::End, cx)))
            .on_action(cx.listener(|this, _: &Play, _, cx| {
                let on = !this.player.is_playing();
                this.player.play(on, this.project.duration());
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Mute, _, cx| {
                this.player.muted = !this.player.muted;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Next, _, cx| this.step(1., cx)))
            .on_action(cx.listener(|this, _: &Previous, _, cx| this.step(-1., cx)))
            .on_action(cx.listener(|this, _: &NextKey, _, cx| this.step_key(true, cx)))
            .on_action(cx.listener(|this, _: &PreviousKey, _, cx| this.step_key(false, cx)))
            .on_action(cx.listener(|this, _: &First, _, cx| this.seek(0., cx)))
            .on_action(cx.listener(|this, _: &Last, _, cx| this.seek(f32::MAX, cx)))
            .on_action(cx.listener(|this, edit: &Edit, window, cx| match edit {
                Edit::Write(field, value) => this.write(*field, value, cx),
                Edit::Source(field) => this.type_source(*field, window, cx),
                Edit::Key(field) => {
                    this.edit(cx, |project, time| project.toggle_field_key(*field, time));
                }
                Edit::Reset(field) => this.edit(cx, |project, _| project.reset(*field)),
            }))
    }

    /// Goes one step back, or forth again.
    fn turn(&mut self, back: bool, cx: &mut Context<Self>) {
        let turned = if back { self.project.undo() } else { self.project.redo() };
        let count = self.project.records().count();
        if turned && self.selected().is_some_and(|at| at >= count) {
            self.selection = Selection::Project;
        }
        cx.notify();
    }

    fn delete(&mut self, cx: &mut Context<Self>) {
        let next = match self.selection {
            Selection::Project | Selection::Camera => return,
            Selection::Record(at) => {
                let layer = self.project.layer_of(at).filter(|layer| *layer != at);
                self.edit(cx, |project, _| project.remove(at));
                layer.map_or(Selection::Project, Selection::Record)
            }
            Selection::Key(track, nth) => {
                let layer = self.project.layer_of(track);
                self.edit(cx, |project, _| project.remove_key(track, nth));
                layer.map_or(Selection::Camera, Selection::Record)
            }
        };
        self.select(next, cx);
    }

    fn duplicate(&mut self, cx: &mut Context<Self>) {
        let Some(at) = self.selected() else { return };
        let mut copy = None;
        self.edit(cx, |project, _| copy = project.duplicate(at));
        if let Some(at) = copy {
            self.select(Selection::Record(at), cx);
        }
    }

    /// Brings the selected layer in front of the next one, or puts it behind the last.
    fn reorder(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(at) = self.selected_layer() else { return };
        let mut moved = None;
        self.edit(cx, |project, _| moved = project.reorder(at, forward));
        if let Some(at) = moved {
            self.select(Selection::Record(at), cx);
        }
    }

    /// Turns a flag of a record on or off.
    pub(super) fn toggle(&mut self, at: usize, flag: &str, cx: &mut Context<Self>) {
        let on = self.project.record(at).is_some_and(|record| record.is(flag));
        self.edit(cx, |project, _| project.set_flag(at, flag, (!on).then_some("True")));
    }

    /// Moves an end of the selected record to the playhead.
    fn trim(&mut self, end: fn(usize) -> Field, cx: &mut Context<Self>) {
        let Some(at) = self.selected() else { return };
        self.edit(cx, |project, time| project.write_field(end(at), time, Number(time)));
    }

    // ── the playhead ──────────────────────────────────────────────────────────

    pub(super) fn seek(&mut self, time: f32, cx: &mut Context<Self>) {
        self.player.seek(self.snap_to_frame(time.clamp(0., self.project.duration())));
        cx.notify();
    }

    fn step(&mut self, frames: f32, cx: &mut Context<Self>) {
        self.player.play(false, self.project.duration());
        self.seek(self.player.time + frames / self.frame_rate(), cx);
    }

    /// Goes to the nearest key or end of a clip after the playhead, or before it.
    fn step_key(&mut self, after: bool, cx: &mut Context<Self>) {
        let (now, near) = (self.player.time, SHORTEST / 10.);
        let nearest = if after {
            self.moments().filter(|time| *time > now + near).min_by(f32::total_cmp)
        } else {
            self.moments().filter(|time| *time < now - near).max_by(f32::total_cmp)
        };
        if let Some(time) = nearest {
            self.seek(time, cx);
        }
    }

    /// The times something begins, ends or is keyed at.
    pub(super) fn moments(&self) -> impl Iterator<Item = f32> {
        self.project.records().flat_map(|record| {
            let ends = (record.verb != Verb::Track).then_some([record.start, record.end]);
            ends.into_iter().flatten().chain(record.keys().map(|key| key.time))
        })
    }

    pub(super) fn frame_rate(&self) -> f32 {
        self.project.setting("m.config.frame_rate").parse().unwrap_or(60.)
    }

    pub(super) fn snap_to_frame(&self, time: f32) -> f32 {
        let rate = self.frame_rate();
        (time * rate).round() / rate
    }
}
