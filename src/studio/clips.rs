//! What a row of the timeline shows of its record: a bar, a mark, or keys.

use super::{
    Selection, Studio,
    commands::{Delete, Edit},
    gesture::{Gesture, unseen},
};
use crate::{
    catalog::{EASINGS, bare},
    config::{EDGE, KEY_REACH, KEY_SIZE},
    project::{Field, HOLD, KeyPart, Record, Verb},
};
use gpui_kit::{
    AnyElement, ClickEvent, Context, Hsla, InteractiveElement, IntoElement, Modifiers, MouseButton,
    MouseDownEvent, ParentElement, SharedString, StatefulInteractiveElement, Styled,
    assets::IconName,
    black,
    component::{ActiveTheme, Icon, menu::ContextMenuExt},
    div,
    prelude::FluentBuilder,
    px,
};

impl Studio {
    /// What a record is in time: a bar, a mark or its keys.
    pub(super) fn content(
        &self,
        at: usize,
        record: &Record<'_>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        match record.verb {
            Verb::Layer => self.bar(record, theme.blue, cx),
            Verb::Clip => self.bar(record, theme.green, cx),
            Verb::Act => self.bar(record, theme.magenta, cx),
            Verb::Modify => div().into_any_element(),
            Verb::At => div()
                .id("mark")
                .absolute()
                .left(self.at(record.start))
                .top_1()
                .bottom_1()
                .px_2()
                .rounded_r(theme.radius)
                .bg(solid(theme.cyan))
                .text_color(black())
                .text_xs()
                .cursor_move()
                .child(SharedString::new(record.title()))
                .on_drag(Gesture::Shift(record.start), unseen)
                .into_any_element(),
            Verb::Track => {
                let keys = record
                    .keys()
                    .enumerate()
                    .map(|(nth, key)| self.key(at, nth, key.time, key.ease == HOLD, cx));
                div().absolute().inset_0().children(keys).into_any_element()
            }
        }
    }

    /// A bar from the start of a record to its end: dragged to move it, its ends to trim it.
    fn bar(&self, record: &Record<'_>, color: Hsla, cx: &Context<Self>) -> AnyElement {
        let end = |id: &'static str, end: fn(usize) -> Field, from: f32| {
            div()
                .id(id)
                .absolute()
                .top_0()
                .bottom_0()
                .w(EDGE)
                .cursor_ew_resize()
                .hover(|style| style.bg(black().opacity(0.25)))
                .on_drag(Gesture::Trim(end, from), unseen)
        };
        let width = px((record.end - record.start) * self.scale()).max(px(3.));
        div()
            .id("bar")
            .absolute()
            .top(px(3.))
            .bottom(px(3.))
            .left(self.at(record.start))
            .w(width)
            .px_3()
            .rounded(cx.theme().radius)
            .overflow_hidden()
            .bg(solid(color))
            .text_color(black())
            .when(record.is("hidden"), |bar| {
                bar.bg(color.opacity(0.25)).text_color(cx.theme().muted_foreground)
            })
            .text_xs()
            .truncate()
            .cursor_move()
            .child(SharedString::new(record.title()))
            .on_drag(Gesture::Shift(record.start), unseen)
            .child(end("start", Field::Start, record.start).left_0())
            .child(end("end", Field::End, record.end).right_0())
            .into_any_element()
    }

    /// A key: a diamond, or a square if its value holds. Its menu has every easing.
    fn key(
        &self,
        track: usize,
        nth: usize,
        time: f32,
        holds: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let chosen = self.chosen.has(Selection::Key(track, nth));
        let color = if chosen { cx.theme().primary } else { cx.theme().yellow };
        let icon = if holds { IconName::Square } else { IconName::Diamond };
        let select = Selection::Key(track, nth);
        div()
            .id(("key", nth))
            .absolute()
            .left(self.at(time) - KEY_REACH / 2.)
            .w(KEY_REACH)
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .child(Icon::new(icon).size(KEY_SIZE + px(4.)).text_color(color))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.focus.focus(window, cx);
                    this.press_on(select, event.modifiers, cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, _, cx| {
                    this.press_on(select, Modifiers::default(), cx);
                }),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.click_on(select, event.modifiers(), cx);
            }))
            .on_drag(Gesture::Shift(time), unseen)
            .context_menu(move |menu, _, _| {
                let ease = Field::Key(track, nth, KeyPart::Ease);
                let menu = menu
                    .menu("Delete", Box::new(Delete))
                    .separator()
                    .menu("hold", Box::new(Edit::Write(ease, HOLD.into())))
                    .scrollable(true);
                EASINGS.iter().fold(menu, |menu, curve| {
                    let edit = Edit::Write(ease, curve.source.into());
                    menu.menu(bare(curve.source), Box::new(edit))
                })
            })
    }
}

/// A color of the theme, light enough for black text on it in any theme.
const fn solid(color: Hsla) -> Hsla {
    Hsla { l: 0.68, a: 1., ..color }
}
