//! What is dragged with the pointer. A drag is one edit: each move takes back what the last one
//! did and does it again from where the pointer is, so a drag never adds up its own rounding.

use super::{Studio, control::Slot, viewer::pose};
use crate::{
    config::{INSET, MAX_ZOOM, SHORTEST, SNAP},
    project::{Field, Number, Value, spell},
};
use gpui_kit::{
    App, AppContext, Context, DragMoveEvent, Empty, Entity, IntoElement, Modifiers, Pixels, Point,
    Render, Window, px,
};

/// What is dragged, and what it was like before.
#[derive(Clone, Copy)]
pub(super) enum Gesture {
    /// The playhead.
    Seek,
    /// A color, on the picker.
    Pick(Field),
    /// A number, by a control of it.
    Scrub(Slot, f32),
    /// A record in time.
    Shift(usize, f32),
    /// An end of a record.
    Trim(Field, f32),
    /// A key in time.
    Key(usize, usize, f32),
    /// A layer in the picture.
    Move(usize, [f32; 3]),
    /// A layer's size, or its turn, about its center.
    Grow(usize, f32, Point<Pixels>),
    Turn(usize, f32, Point<Pixels>),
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
        if let Gesture::Seek = gesture {
            return self.seek(self.time_at(to.x), cx);
        }
        if self.dragging {
            self.project.rewind();
        } else {
            self.project.begin();
            self.dragging = true;
        }
        self.apply(gesture, to, keys);
        cx.notify();
    }

    fn apply(&mut self, gesture: Gesture, to: Point<Pixels>, keys: Modifiers) {
        let by = to - self.press;
        let time = by.x / px(self.scale());
        let now = self.player.time;
        match gesture {
            Gesture::Seek => {}
            Gesture::Pick(field) => self.pick_color(field, to),
            Gesture::Scrub(slot, from) => {
                let pace = if keys.shift {
                    10.
                } else if keys.alt {
                    0.1
                } else {
                    1.
                };
                let kind = self.project.kind_of(slot.field);
                let number = from + by.x / px(1.) * pace * slot.pace(kind, from);
                let value = slot.put(&self.project, now, spell(kind, number));
                self.project.write_field(slot.field, now, value);
            }
            Gesture::Shift(at, from) => {
                let moved = self.snap(from + time, keys).max(0.) - from;
                self.project.shift(at, moved);
            }
            Gesture::Trim(field, from) => {
                let to = Number(self.snap(from + time, keys).max(0.));
                self.project.write_field(field, now, to);
            }
            Gesture::Key(track, nth, from) => {
                let moved = self.snap(from + time, keys).max(0.) - from;
                self.project.move_key(track, nth, moved);
            }
            Gesture::Move(layer, [x, y, z]) => {
                let unit = px(self.unit());
                let mut by = [by.x / unit, -(by.y / unit)];
                if keys.shift {
                    by[usize::from(by[0].abs() > by[1].abs())] = 0.;
                }
                self.pose(layer, 0, Value::Point([x + by[0], y + by[1], z]));
            }
            Gesture::Grow(layer, from, center) => {
                let reach = |point: Point<Pixels>| (point - center).magnitude() as f32;
                let grown = from * reach(to) / reach(self.press).max(1.);
                self.pose(layer, 1, Value::Number(grown.max(SHORTEST / 10.)));
            }
            Gesture::Turn(layer, from, center) => {
                let angle = |point: Point<Pixels>| {
                    let arm = point - center;
                    f32::atan2(-(arm.y / px(1.)), arm.x / px(1.)).to_degrees()
                };
                let turned = from + angle(to) - angle(self.press);
                let turned = if keys.shift { (turned / 15.).round() * 15. } else { turned };
                self.pose(layer, 2, Value::Number(turned));
            }
        }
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
