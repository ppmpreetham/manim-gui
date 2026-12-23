//! The viewer: the picture, handles on the layer that is selected, and the transport.

use super::{
    Selection, Studio,
    commands::{First, Last, Mute, Next, NextKey, Play, Previous, PreviousKey},
    gesture::{Gesture, unseen},
    goods::Goods,
    label::label,
    player::fit,
    toolbar::command,
};
use crate::{
    catalog::{CAMERA, POSE, Role},
    config::HANDLES,
    project::{Field, Value},
};
use gpui_kit::{
    AnyElement, App, BorderStyle, Bounds, ClickEvent, Context, Div, InteractiveElement,
    IntoElement, MouseButton, MouseDownEvent, ParentElement, Pixels, Point, SharedString,
    StatefulInteractiveElement, Styled, Window,
    assets::IconName,
    base::ElementExt,
    black, canvas,
    component::{ActiveTheme, h_flex, v_flex},
    div, outline, point,
    prelude::FluentBuilder,
    px, size, white,
};
use std::fmt::{Display, Formatter, Result};

/// A property of a layer's pose, by its place among them.
pub(super) fn pose(layer: usize, property: usize) -> Field {
    Field::Prop(Some(layer), &POSE[property])
}

impl Studio {
    pub(super) fn viewer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let picture = self.player.picture();
        let screen = self.screen();
        let edge = if cx.theme().is_dark() { white() } else { black() }.opacity(0.1);
        let paint = move |_: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
            if let Some(picture) = picture
                && let Err(error) = window.paint_dynamic_texture(screen, picture)
            {
                eprintln!("the picture was not painted: {error}");
            }
            window.paint_quad(outline(screen, edge, BorderStyle::Solid));
        };
        // a press on a layer selects it and goes on to move it; one beside them all frames them
        let held =
            if self.is_held(self.press) { Gesture::Move } else { Gesture::Frame(self.press) };
        let stage = div()
            .id("stage")
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .bg(cx.theme().muted)
            .on_prepaint(cx.processor(|this, bounds: Bounds<Pixels>, window, cx| {
                if this.stage != bounds {
                    this.stage = bounds;
                    cx.on_next_frame(window, |_, _, cx| cx.notify());
                }
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::pick))
            .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                let on = this.layer_at(event.position()).map(Selection::Record);
                this.click_on(on.unwrap_or(Selection::Project), event.modifiers(), cx);
            }))
            .on_drag(held, unseen)
            .on_drop(cx.listener(Self::drop_on_stage))
            .child(canvas(|_, _, _| {}, paint).absolute().size_full())
            .children(self.held_layers().filter_map(|layer| self.handles(layer, cx)))
            .children(self.frame(cx));
        v_flex().size_full().child(stage).child(self.transport(cx))
    }

    /// Where the picture is in the window.
    fn screen(&self) -> Bounds<Pixels> {
        let side = |name| self.project.setting(name).parse().unwrap_or(1.);
        let aspect: f32 = side("m.config.pixel_width") / side("m.config.pixel_height");
        fit(self.stage.inset(px(16.)), aspect.max(0.01))
    }

    /// How many pixels of the window a unit of the scene is.
    pub(super) fn unit(&self) -> f32 {
        let high: f32 = self.project.setting("m.config.frame_height").parse().unwrap_or(8.);
        let zoom = self.project.read(Field::Prop(None, &CAMERA[1]), self.player.time);
        self.screen().size.height / px(1.) / high * zoom.number().unwrap_or(1.)
    }

    /// Where a layer is in the window.
    fn place_of(&self, layer: usize) -> Option<Bounds<Pixels>> {
        self.place(self.project.layers().position(|(at, _)| at == layer)?)
    }

    /// Where the layer is that comes `nth` among the layers.
    fn place(&self, nth: usize) -> Option<Bounds<Pixels>> {
        let (own, screen) = (self.player.box_of(nth)?, self.screen());
        let at = point(screen.size.width * own.origin.x, screen.size.height * own.origin.y);
        let size = size(screen.size.width * own.size.width, screen.size.height * own.size.height);
        Some(Bounds { origin: screen.origin + at, size })
    }

    /// The layer in front at a place.
    fn layer_at(&self, place: Point<Pixels>) -> Option<usize> {
        let near = |nth| self.place(nth).is_some_and(|own| own.dilate(px(4.)).contains(&place));
        let layers = self.project.layers().enumerate();
        let hit = layers.filter(|(nth, (_, layer))| !layer.is("locked") && near(*nth)).last();
        hit.map(|(_, (at, _))| at)
    }

    /// Whether a layer that is held is at a place.
    fn is_held(&self, place: Point<Pixels>) -> bool {
        self.held_layers().filter_map(|layer| self.place_of(layer)).any(|own| own.contains(&place))
    }

    /// Selects what the pointer is pressed on. What is selected already stays so while the press
    /// is on it, or on a handle around it, to be dragged; a second click goes to what is in front.
    fn pick(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.commit(window, cx);
        self.focus.focus(window, cx);
        let front = self.layer_at(event.position);
        if event.modifiers.shift || event.modifiers.secondary(cx) {
            if let Some(front) = front {
                self.press_on(Selection::Record(front), event.modifiers, cx);
            }
            return cx.notify();
        }
        let own = self.held_layers().last().and_then(|at| self.place_of(at));
        let by_own = own.is_some_and(|own| own.dilate(HANDLES).contains(&event.position));
        if event.click_count > 1 || !(self.is_held(event.position) || by_own && front.is_none()) {
            self.select(front.map_or(Selection::Project, Selection::Record), cx);
        }
        cx.notify();
    }

    /// Selects the layers a frame touches, with those that were selected as it was begun.
    pub(super) fn select_within(&mut self, frame: Bounds<Pixels>) {
        self.chosen.copy(&self.before.chosen);
        for (nth, (at, layer)) in self.project.layers().enumerate() {
            let own = Selection::Record(at);
            if !layer.is("locked")
                && !self.chosen.has(own)
                && self.place(nth).is_some_and(|place| place.intersects(&frame))
            {
                self.chosen.add(own);
            }
        }
    }

    /// The frame being drawn around layers.
    fn frame(&self, cx: &Context<Self>) -> Option<Div> {
        let Some(Gesture::Frame(to)) = self.drag else { return None };
        let frame = Bounds::from_corners(self.press.min(&to), self.press.max(&to));
        let at = frame.origin - self.stage.origin;
        let blue = cx.theme().blue;
        let frame = div().absolute().left(at.x).top(at.y).w(frame.size.width).h(frame.size.height);
        Some(frame.border_1().border_color(blue).bg(blue.opacity(0.12)))
    }

    /// Adds a shape where it is dropped; anything else goes to the layer it is dropped on.
    fn drop_on_stage(&mut self, goods: &Goods, window: &mut Window, cx: &mut Context<Self>) {
        let place = window.mouse_position();
        let Goods::Entry(entry) = *goods else {
            return self.drop_at(*goods, self.layer_at(place), self.player.time, window, cx);
        };
        if entry.role != Role::Mobject {
            return self.drop_at(*goods, self.layer_at(place), self.player.time, window, cx);
        }
        let from = (place - self.screen().center()).map(|side| side / px(self.unit()));
        let span = self.player.time..self.project.duration();
        if let Some(at) = self.insert(entry, None, span, cx) {
            self.pose(at, 0, Value::Point([from.x, -from.y, 0.]));
        }
    }

    /// The outline of a layer that is selected: drag it to move, a corner to grow, the knob to
    /// turn. Only the main one has these; the others go along.
    fn handles(&self, layer: usize, cx: &Context<Self>) -> Option<AnyElement> {
        let own = self.place_of(layer)?;
        let bounds = own.dilate(px(6.));
        let at = bounds.origin - self.stage.origin;
        let knob = |id: &'static str| {
            div()
                .id(id)
                .absolute()
                .size_3()
                .rounded_full()
                .bg(white())
                .border_2()
                .border_color(cx.theme().blue)
        };
        let half = px(-6.);
        let corner = |id, right: bool, bottom: bool| {
            knob(id)
                .map(|knob| if right { knob.right(half) } else { knob.left(half) })
                .map(|knob| if bottom { knob.bottom(half) } else { knob.top(half) })
                .map(|knob| {
                    if right == bottom {
                        knob.cursor_nwse_resize()
                    } else {
                        knob.cursor_nesw_resize()
                    }
                })
                .on_drag(Gesture::Grow(own.center()), unseen)
        };
        let outline = div()
            .id(("handles", layer))
            .absolute()
            .left(at.x)
            .top(at.y)
            .w(bounds.size.width)
            .h(bounds.size.height)
            .border_1()
            .border_color(cx.theme().blue)
            .cursor_move()
            .on_drag(Gesture::Move, unseen)
            .when(self.selected_layer() == Some(layer), |outline| {
                outline
                    .child(corner("top-left", false, false))
                    .child(corner("top-right", true, false))
                    .child(corner("bottom-left", false, true))
                    .child(corner("bottom-right", true, true))
                    .child(
                        knob("turn")
                            .top(px(-24.))
                            .left(bounds.size.width / 2. + half)
                            .cursor_grab()
                            .on_drag(Gesture::Turn(own.center()), unseen),
                    )
            });
        Some(outline.into_any_element())
    }

    fn transport(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (time, duration) = (self.player.time, self.project.duration());
        let play = if self.player.is_playing() { IconName::Pause } else { IconName::Play };
        let speaker = if self.player.muted { IconName::VolumeX } else { IconName::Volume2 };
        let clock = label(format_args!("{} / {}", Clock(time), Clock(duration)));
        h_flex()
            .relative()
            .h_10()
            .px_2()
            .gap_1()
            .justify_center()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(command::<First>("first", IconName::SkipBack, "To the start"))
            .child(command::<PreviousKey>("previous-key", IconName::ChevronFirst, "Previous key"))
            .child(command::<Previous>("previous", IconName::StepBack, "Previous frame"))
            .child(command::<Play>("play", play, "Play or pause"))
            .child(command::<Next>("next", IconName::StepForward, "Next frame"))
            .child(command::<NextKey>("next-key", IconName::ChevronLast, "Next key"))
            .child(command::<Last>("last", IconName::SkipForward, "To the end"))
            .child(command::<Mute>("mute", speaker, "Sound on or off"))
            .child(
                div()
                    .w(px(170.))
                    .font_family(SharedString::new(&*cx.theme().mono_font_family))
                    .text_xs()
                    .text_center()
                    .child(clock),
            )
            .when(self.player.is_behind(&self.project), |bar| {
                bar.child(
                    div()
                        .absolute()
                        .right_3()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("Updating…"),
                )
            })
    }
}

/// A time as a clock shows it.
struct Clock(f32);

impl Display for Clock {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        write!(f, "{:02}:{:05.2}", (self.0 / 60.) as u32, self.0 % 60.)
    }
}
