//! What is dragged with the pointer. A drag is one edit: each move takes back what the last one
//! did and does it again from where the pointer is, so a drag never adds up its own rounding.

use super::{Selection, Studio, control::Slot, viewer::pose};
use crate::{
    config::{INSET, MAX_ZOOM, SHORTEST, SNAP},
    project::{Field, Number, Project, Value, Verb, spell},
};
use gpui_kit::{
    App, AppContext, Bounds, Context, DragMoveEvent, Empty, Entity, IntoElement, Modifiers, Pixels,
    Point, Render, Subscription, Window, px,
};

/// What is dragged, and what it was like before. What acts on a record or a layer acts on all that
/// are selected.
#[derive(Clone, Copy)]
pub(super) enum Gesture {
    /// The playhead.
    Seek,
    /// A color, on the picker.
    Pick(Field),
    /// A number, by a control of it.
    Scrub(Slot, f32),
    /// What is selected, in time: what is held is at this one.
    Shift(f32),
    /// The starts or the ends of what is selected.
    Trim(fn(usize) -> Field, f32),
    /// The layers, in the picture.
    Move,
    /// Their sizes, or their turns, by how the pointer goes about a center.
    Grow(Point<Pixels>),
    Turn(Point<Pixels>),
    /// A frame around the layers to select, to where the pointer is.
    Frame(Point<Pixels>),
}

/// What a gesture carries along with the pointer: nothing.
pub(super) struct Unseen;

impl Render for Unseen {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

pub(super) fn unseen(
    _: &Gesture,
    _: Point<Pixels>,
    _: &mut Window,
    cx: &mut App,
) -> Entity<Unseen> {
    cx.new(|_| Unseen)
}

impl Studio {
    pub(super) fn drag(
        &mut self,
        event: &DragMoveEvent<Gesture>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (gesture, to, keys) = (*event.drag(cx), event.event.position, event.event.modifiers);
        if self.drag.is_none() {
            self.before.chosen.copy(&self.chosen);
            self.before.is_saved = !self.is_unsaved();
        }
        match gesture {
            Gesture::Seek => self.seek(self.time_at(to.x), cx),
            Gesture::Frame(_) => {
                self.drag = Some(Gesture::Frame(to));
                self.select_within(Bounds::from_corners(self.press.min(&to), self.press.max(&to)));
                return cx.notify();
            }
            _ if self.is_changing() => {
                self.project.rewind();
                self.chosen.copy(&self.before.chosen);
                self.apply(gesture, to, keys);
            }
            _ => {
                self.project.begin();
                self.apply(gesture, to, keys);
            }
        }
        self.drag = Some(gesture);
        cx.notify();
    }

    /// Whether the project is being changed by a drag.
    pub(super) const fn is_changing(&self) -> bool {
        !matches!(self.drag, None | Some(Gesture::Seek | Gesture::Frame(_)))
    }

    /// Lets Escape give up a drag, before anything that has the focus hears of it.
    pub(super) fn give_up_on_escape(cx: &mut Context<Self>) -> Subscription {
        let studio = cx.entity().downgrade();
        cx.intercept_keystrokes(move |event, window, cx| {
            if event.keystroke.key != "escape" {
                return;
            }
            let carried = cx.stop_active_drag(window);
            let dragged = studio.update(cx, |this, cx| this.give_up(cx)).unwrap_or(false);
            if carried || dragged {
                cx.stop_propagation();
            }
        })
    }

    /// Puts what is dragged back to how it was; nothing is left to undo.
    fn give_up(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(gesture) = self.drag.take() else { return false };
        match gesture {
            Gesture::Seek => self.seek(self.before.time, cx),
            Gesture::Frame(_) => self.chosen.copy(&self.before.chosen),
            _ => {
                self.project.rewind();
                self.chosen.copy(&self.before.chosen);
                if self.before.is_saved {
                    self.saved = self.project.revision();
                }
            }
        }
        cx.notify();
        true
    }

    fn apply(&mut self, gesture: Gesture, to: Point<Pixels>, keys: Modifiers) {
        let by = to - self.press;
        let time = by.x / px(self.scale());
        let now = self.player.time;
        let Self { project, chosen, .. } = self;
        match gesture {
            Gesture::Seek | Gesture::Frame(_) => {}
            Gesture::Pick(field) => self.pick_color(field, to),
            Gesture::Scrub(slot, from) => {
                let pace = if keys.shift {
                    10.
                } else if keys.alt {
                    0.1
                } else {
                    1.
                };
                let kind = project.kind_of(slot.field);
                let number = from + by.x / px(1.) * pace * slot.pace(kind, from);
                self.put(slot, spell(kind, number));
            }
            Gesture::Shift(from) => {
                let first = chosen.iter().filter_map(|own| begins(project, own));
                let first = first.min_by(f32::total_cmp).unwrap_or(from);
                let moved = (self.snap(from + time, keys) - from).max(-first);
                self.chosen.each(&mut self.project, |project, own, carried| match own {
                    Selection::Record(at) if !carried => project.shift(at, moved),
                    Selection::Key(track, nth) if !carried => project.move_key(track, nth, moved),
                    _ => {}
                });
            }
            Gesture::Trim(end, from) => {
                let moved = self.snap(from + time, keys).max(0.) - from;
                self.chosen.each(&mut self.project, |project, own, _| {
                    if let Selection::Record(at) = own
                        && let Some(old) = project.read(end(at), now).number()
                    {
                        project.write_field(end(at), now, Number((old + moved).max(0.)));
                    }
                });
            }
            Gesture::Move => {
                let unit = px(self.unit());
                let mut by = [by.x / unit, -(by.y / unit)];
                if keys.shift {
                    by[usize::from(by[0].abs() > by[1].abs())] = 0.;
                }
                self.pose_each(0, |old| {
                    let [x, y, z] = if let Value::Point(old) = old { old } else { [0.; 3] };
                    Value::Point([x + by[0], y + by[1], z])
                });
            }
            Gesture::Grow(center) => {
                let reach = |point: Point<Pixels>| (point - center).magnitude() as f32;
                let grown = reach(to) / reach(self.press).max(1.);
                self.pose_each(1, |old| {
                    Value::Number((old.number().unwrap_or(1.) * grown).max(SHORTEST / 10.))
                });
            }
            Gesture::Turn(center) => {
                let angle = |point: Point<Pixels>| {
                    let arm = point - center;
                    f32::atan2(-(arm.y / px(1.)), arm.x / px(1.)).to_degrees()
                };
                let by = angle(to) - angle(self.press);
                self.pose_each(2, |old| {
                    let turned = old.number().unwrap_or(0.) + by;
                    let step = |angle: f32| (angle / 15.).round() * 15.;
                    Value::Number(if keys.shift { step(turned) } else { turned })
                });
            }
        }
    }

    /// Puts a number in a field, or in one axis of it, of everything that is selected.
    pub(super) fn put(&mut self, slot: Slot, number: Value<'static>) {
        let now = self.player.time;
        self.chosen.each_field(&mut self.project, slot.field, |project, field| {
            let value = Slot { field, ..slot }.put(project, now, number);
            project.write_field(field, now, value);
        });
    }

    /// Changes a property of the pose of every layer that is held.
    fn pose_each(&mut self, property: usize, change: impl Fn(Value<'_>) -> Value<'static>) {
        let now = self.player.time;
        let turn = |project: &mut Project, layer| {
            let value = change(project.read(pose(layer, property), now));
            project.write_field(pose(layer, property), now, value);
        };
        // what acts on a layer stands for it only while it is selected alone
        if self.chosen.count() < 2 {
            if let Some(layer) = self.selected_layer() {
                turn(&mut self.project, layer);
            }
            return;
        }
        self.chosen.each(&mut self.project, |project, own, _| {
            if let Selection::Record(at) = own
                && project.record(at).is_some_and(|r| r.verb == Verb::Layer && !r.is("locked"))
            {
                turn(project, at);
            }
        });
    }

    /// Writes a property of a layer's pose.
    pub(super) fn pose(&mut self, layer: usize, property: usize, value: Value<'_>) {
        self.project.write_field(pose(layer, property), self.player.time, value);
    }

    /// How many pixels of the timeline a second is.
    pub(super) fn scale(&self) -> f32 {
        let width = (self.track.size.width - INSET * 2.).max(px(1.)) / px(1.);
        width * self.zoom / self.project.duration().max(SHORTEST)
    }

    /// The time at a place across the window.
    pub(super) fn time_at(&self, x: Pixels) -> f32 {
        ((x - self.track.left() - INSET + self.scroll) / px(self.scale())).max(0.)
    }

    /// The nearest edge of something to a time, or else the nearest frame; the time itself while
    /// Alt is held.
    pub(super) fn snap(&self, time: f32, keys: Modifiers) -> f32 {
        if keys.alt {
            return time;
        }
        let reach = SNAP / px(self.scale());
        self.moments()
            .chain([0., self.player.time, self.project.duration()])
            .filter(|moment| (moment - time).abs() < reach)
            .min_by(|a, b| (a - time).abs().total_cmp(&(b - time).abs()))
            .unwrap_or_else(|| self.snap_to_frame(time))
    }

    /// Zooms the timeline about a place, or the playhead; all the way out by 0.
    pub(super) fn zoom_by(&mut self, by: f32, about: Option<Pixels>, cx: &mut Context<Self>) {
        let playhead =
            self.track.left() + INSET - self.scroll + px(self.player.time * self.scale());
        let about = about.unwrap_or(playhead);
        let time = self.time_at(about);
        self.zoom = (self.zoom * by).clamp(1., MAX_ZOOM);
        self.scroll_to(INSET + px(time * self.scale()) - (about - self.track.left()), cx);
    }

    pub(super) fn scroll_to(&mut self, scroll: Pixels, cx: &mut Context<Self>) {
        let most = self.track.size.width * (self.zoom - 1.);
        self.scroll = scroll.clamp(px(0.), most.max(px(0.)));
        cx.notify();
    }
}

/// When something that is selected begins; a track with its first key.
fn begins(project: &Project, own: Selection) -> Option<f32> {
    let record = project.record(own.record()?)?;
    match own {
        Selection::Key(_, nth) => record.keys().nth(nth).map(|key| key.time),
        _ if record.verb == Verb::Track => record.keys().next().map(|key| key.time),
        _ => Some(record.start),
    }
}
