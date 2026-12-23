//! The timeline: a row for each layer, clip, call and track, over the ruler's seconds.

use super::{
    Selection, Studio,
    commands::{Compact, Delete, Duplicate, Hide, TrimEnd, TrimStart, ZoomFit, ZoomIn, ZoomOut},
    control::Slot,
    gesture::{Gesture, unseen},
    goods::{Goods, Label},
    label::{Words, label},
    lanes::Lane,
    toolbar::command,
};
use crate::{
    config::{INSET, LANE, NAMES_WIDTH, TICK},
    project::{Field, Record, Verb},
};
use gpui_kit::{
    AnyElement, Bounds, ClickEvent, Context, InteractiveElement, IntoElement, Modifiers,
    MouseButton, MouseDownEvent, ParentElement, Pixels, ScrollDelta, ScrollEvent, SharedString,
    StatefulInteractiveElement, Styled, Window,
    assets::IconName,
    base::ElementExt,
    component::{
        ActiveTheme, Selectable, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::Input,
        menu::ContextMenuExt,
        v_flex,
    },
    div,
    prelude::FluentBuilder,
    px, uniform_list,
};
use std::ops::Range;

impl Studio {
    pub(super) fn timeline(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let rows = cx.processor(|this, range: Range<usize>, _, cx| {
            let lanes = this.lanes().enumerate().skip(range.start).take(range.len());
            lanes.map(|(row, lane)| this.lane(row, lane, cx)).collect()
        });
        let head = self.at(self.player.time);
        let playhead = div()
            .absolute()
            .top_0()
            .bottom_0()
            .left(NAMES_WIDTH + head)
            .w(px(1.))
            .bg(cx.theme().red);
        v_flex()
            .id("timeline")
            .relative()
            .size_full()
            .bg(cx.theme().background)
            .on_scroll(cx.listener(Self::wheel))
            .child(self.ruler(cx))
            .child(uniform_list("lanes", self.lanes().count(), rows).flex_1())
            .when(head >= px(0.) && head <= self.track.size.width, |panel| panel.child(playhead))
            .when(self.project.layers().next().is_none(), |panel| {
                panel.child(
                    div()
                        .absolute()
                        .inset_0()
                        .pt(px(96.))
                        .text_center()
                        .text_color(cx.theme().muted_foreground)
                        .child("Drag a shape from the library onto the picture or the timeline."),
                )
            })
    }

    /// Where a time is across the lanes.
    pub(super) fn at(&self, time: f32) -> Pixels {
        INSET + px(time * self.scale()) - self.scroll
    }

    /// Zooms with the control key, scrolls sideways with shift or a sideways wheel.
    fn wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let by = match event.delta {
            ScrollDelta::Pixels(by) => by,
            ScrollDelta::Lines(by) => by.map(|lines| LANE * lines),
            ScrollDelta::Pages(by) => by.map(|pages| self.track.size.width * pages),
        };
        if event.modifiers.secondary(cx) {
            cx.stop_propagation();
            self.zoom_by(1.2_f32.powf(by.y / LANE), Some(event.position.x), cx);
        } else if event.modifiers.shift || by.x != px(0.) {
            cx.stop_propagation();
            let by = if by.x == px(0.) { by.y } else { by.x };
            self.scroll_to(self.scroll - by, cx);
        }
    }

    /// The seconds, at a spacing that leaves room for their labels.
    fn ruler(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let steps = [0.05, 0.1, 0.25, 0.5, 1., 2., 5., 10., 30., 60., 300., 600.];
        let step: f32 = steps.into_iter().find(|step| step * self.scale() >= TICK).unwrap_or(1800.);
        let first = (self.scroll / px(self.scale()) / step).floor() as usize;
        let last = ((self.scroll + self.track.size.width) / px(self.scale()) / step) as usize;
        let ticks = (first..=last).map(|nth| nth as f32 * step).map(|time| {
            div()
                .absolute()
                .left(self.at(time))
                .h_full()
                .pl_1()
                .border_l_1()
                .whitespace_nowrap()
                .border_color(cx.theme().border)
                .child(label(format_args!("{time}s")))
        });
        let lane = div()
            .id("ruler")
            .relative()
            .flex_1()
            .h_full()
            .overflow_hidden()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .cursor_pointer()
            .on_prepaint(cx.processor(|this, bounds: Bounds<Pixels>, window, cx| {
                if this.track != bounds {
                    this.track = bounds;
                    cx.on_next_frame(window, |_, _, cx| cx.notify());
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    this.seek(this.time_at(event.position.x), cx);
                }),
            )
            .on_drag(Gesture::Seek, unseen)
            .children(ticks);
        let tools = h_flex()
            .w(NAMES_WIDTH)
            .px_2()
            .gap_1()
            .child(
                command::<Compact>(
                    "compact",
                    IconName::ListTree,
                    "Only the selected layer's clips",
                )
                .small()
                .selected(self.compact),
            )
            .child(command::<ZoomOut>("zoom-out", IconName::ZoomOut, "Zoom out").small())
            .child(command::<ZoomIn>("zoom-in", IconName::ZoomIn, "Zoom in").small())
            .child(command::<ZoomFit>("fit", IconName::MoveHorizontal, "See it all").small());
        h_flex()
            .h(LANE)
            .flex_none()
            .border_b_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().sidebar)
            .child(tools)
            .child(lane)
    }

    fn lane(&self, row: usize, lane: Lane, cx: &mut Context<Self>) -> AnyElement {
        let (at, inner) = match lane {
            Lane::Camera => (None, false),
            Lane::Record(at, inner) => (Some(at), inner),
        };
        let record = at.and_then(|at| self.project.record(at));
        let selection = at.map_or(Selection::Camera, Selection::Record);
        let chosen = self.chosen.has(selection) || (at.is_some() && self.selected() == at);
        let layer = at.and_then(|at| self.project.layer_of(at));
        let wrong = at.is_some() && self.faulty() == at;
        h_flex()
            .id(("lane", row))
            .w_full()
            .h(LANE)
            .border_b_1()
            .border_color(cx.theme().border.opacity(0.5))
            .when(chosen, |line| line.bg(cx.theme().list_active))
            .when(!chosen, |line| line.hover(|style| style.bg(cx.theme().list_hover)))
            .when(wrong, |line| line.bg(cx.theme().danger.opacity(0.2)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    this.focus.focus(window, cx);
                    match at {
                        Some(to) if event.modifiers.shift => this.select_to(to, cx),
                        Some(_) => this.press_on(selection, event.modifiers, cx),
                        None => this.select(selection, cx),
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, _, cx| {
                    if at.is_none() || this.selected() != at {
                        this.press_on(selection, Modifiers::default(), cx);
                    }
                }),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                this.click_on(selection, event.modifiers(), cx);
            }))
            .drag_over::<Goods>(|style, _, _, cx| style.bg(cx.theme().drop_target))
            .on_drop(cx.listener(move |this, goods: &Goods, window, cx| {
                let place = window.mouse_position().x;
                let time =
                    if place < this.track.left() { this.player.time } else { this.time_at(place) };
                let time = this.snap(time, window.modifiers());
                this.drop_at(*goods, layer, time, window, cx);
            }))
            .child(self.name(at, inner, record.as_ref(), cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .h_full()
                    .overflow_hidden()
                    .children(at.zip(record).map(|(at, record)| self.content(at, &record, cx))),
            )
            .context_menu(move |menu, _, _| {
                let some = at.is_some();
                menu.menu_with_enable("Duplicate", Box::new(Duplicate), some)
                    .menu_with_enable("Show or hide", Box::new(Hide), some)
                    .menu_with_enable("Trim start to the playhead", Box::new(TrimStart), some)
                    .menu_with_enable("Trim end to the playhead", Box::new(TrimEnd), some)
                    .separator()
                    .menu_with_enable("Delete", Box::new(Delete), some)
            })
            .into_any_element()
    }

    /// The left of a row: what it is, and a layer's switches.
    fn name(
        &self,
        at: Option<usize>,
        inner: bool,
        record: Option<&Record<'_>>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let icon = match record.map(|record| record.verb) {
            None => IconName::Camera,
            Some(Verb::Layer) => IconName::Shapes,
            Some(Verb::Modify | Verb::Act) => IconName::WandSparkles,
            Some(Verb::Clip) => IconName::Sparkles,
            Some(Verb::At) => IconName::Clapperboard,
            Some(Verb::Track) => IconName::Diamond,
        };
        let text = match record {
            None => "Camera".into(),
            Some(record) if record.verb == Verb::Layer => SharedString::new(record.name),
            Some(record) if record.verb == Verb::Track => label(Words(record.title())),
            Some(record) => SharedString::new(record.title()),
        };
        let is_layer = record.is_some_and(|record| record.verb == Verb::Layer);
        let named = at.filter(|_| is_layer);
        let typed = named.is_some_and(|at| self.is_typing(Field::Name(at)));
        h_flex()
            .id("name")
            .w(NAMES_WIDTH)
            .h_full()
            .flex_none()
            .px_2()
            .gap_2()
            .border_r_1()
            .border_color(cx.theme().border)
            .when(inner, |name| name.pl_8().text_color(cx.theme().muted_foreground))
            .child(icon)
            .child(if typed {
                Input::new(&self.input).xsmall().focus_bordered(false).into_any_element()
            } else {
                div().flex_1().truncate().child(text).into_any_element()
            })
            .when_some(named, |name, at| {
                name.on_drag(Goods::Layer(at), Label::of).on_click(cx.listener(
                    move |this, event: &ClickEvent, window, cx| {
                        if event.click_count() == 2 {
                            this.start_typing(Slot::from(Field::Name(at)), false, window, cx);
                        }
                    },
                ))
            })
            .when_some(record.zip(at), |name, (record, at)| {
                let hidden = record.is("hidden");
                let eye = if hidden { IconName::EyeOff } else { IconName::Eye };
                let lock = if record.is("locked") { IconName::Lock } else { IconName::LockOpen };
                name.when(is_layer, |name| {
                    name.child(self.flag(at, "solo", IconName::Star, record.is("solo"), cx))
                        .child(self.flag(at, "locked", lock, record.is("locked"), cx))
                })
                .when(record.verb != Verb::Track, |name| {
                    name.child(self.flag(at, "hidden", eye, hidden, cx))
                })
            })
    }

    fn flag(
        &self,
        at: usize,
        flag: &'static str,
        icon: IconName,
        on: bool,
        cx: &Context<Self>,
    ) -> Button {
        Button::new(flag)
            .ghost()
            .small()
            .icon(icon)
            .tooltip(match flag {
                "solo" => "Show only this layer",
                "locked" => "Lock it in the picture",
                _ => "Show or hide",
            })
            .selected(on)
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.toggle(at, flag, cx);
            }))
    }
}
