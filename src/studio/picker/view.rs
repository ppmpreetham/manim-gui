//! How the color picker looks.

use super::{
    Part, Picker,
    surface::{CORNER, KNOB, SIDE, SQUARE, Surface, on_chart},
};
use crate::{
    catalog::{COLORS, bare},
    color::{D65, Format, Hsv, PRIMARIES, Spelled, locus},
    project::Field,
    studio::{
        Studio,
        gesture::{Gesture, unseen},
        label::label,
    },
};
use gpui_kit::{
    Bounds, Context, Div, Entity, Focusable, FontWeight, Hsla, InteractiveElement, IntoElement,
    MouseButton, MouseDownEvent, ParentElement, PathBuilder, Pixels, Rgba,
    StatefulInteractiveElement, Styled, Window,
    assets::IconName,
    base::ElementExt,
    black, canvas,
    component::{
        ActiveTheme, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::{Input, InputState},
        tooltip::Tooltip,
        v_flex,
    },
    div, fill, linear_color_stop, linear_gradient,
    prelude::FluentBuilder,
    px, rgb, size, white,
};

impl Studio {
    /// The picker, for the popover of a field.
    pub(in crate::studio) fn palette(
        &mut self,
        field: Field,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        self.picker.follow(self.project.read(field, self.player.time));
        let color = self.picker.color;
        for (row, format) in self.picker.rows.iter().zip(Format::ALL) {
            let text = label(Spelled(color, format));
            if !row.focus_handle(cx).is_focused(window) && row.read(cx).value() != text {
                row.update(cx, |row, cx| row.set_value(text, window, cx));
            }
        }
        let release = |this: &mut Self, cx: &mut Context<Self>| {
            this.dragging = false;
            cx.notify();
        };
        v_flex()
            .id("palette")
            .w(px(SIDE))
            .gap(px(10.))
            .capture_any_mouse_up(cx.listener(move |this, _, _, cx| release(this, cx)))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| release(this, cx)),
            )
            .child(self.surfaces(cx))
            .child(self.surface(field, cx))
            .child(self.brightness(field, cx))
            .child(v_flex().gap(px(6.)).children(
                self.picker.rows.iter().zip(Format::ALL).map(|(row, way)| self.row(row, way, cx)),
            ))
            .when(self.picker.clipped, |palette| {
                palette.child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("No screen shows that color, so this is the nearest one."),
                )
            })
            .child(self.named(field, cx))
    }

    /// The surfaces there are, to choose one.
    fn surfaces(&self, cx: &Context<Self>) -> Div {
        let theme = cx.theme();
        h_flex().p(px(2.)).gap(px(2.)).rounded_lg().bg(theme.muted).children(Surface::ALL.map(
            |surface| {
                let on = surface == self.picker.surface;
                div()
                    .id(surface.name())
                    .flex_1()
                    .py(px(4.))
                    .rounded_md()
                    .text_center()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if on { theme.foreground } else { theme.muted_foreground })
                    .when(on, |tab| tab.bg(theme.background).shadow_sm())
                    .when(!on, |tab| tab.hover(|tab| tab.text_color(theme.foreground)))
                    .child(surface.name())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.picker.surface = surface;
                        this.picker.draw(window);
                        cx.notify();
                    }))
            },
        ))
    }

    fn surface(&self, field: Field, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let Picker { color, surface, .. } = self.picker;
        let texture = self.picker.drawn.map(|(_, texture)| texture);
        let line = cx.theme().foreground;
        let paint = move |at: Bounds<Pixels>, (), window: &mut Window, _: &mut _| {
            if let Some(texture) = texture
                && let Err(error) = window.paint_dynamic_texture(at, texture)
            {
                eprintln!("the colors were not painted: {error}");
            }
            if surface == Surface::Chart {
                outline(at, locus(), 1.5, line.opacity(0.7), window);
                outline(at, PRIMARIES.into_iter(), 1., line.opacity(0.45), window);
                let dot = Bounds::centered_at(on_chart(at, D65), size(px(6.), px(6.)));
                window.paint_quad(fill(dot, line.opacity(0.45)).corner_radii(px(3.)));
            }
        };
        let (x, y) = surface.knob(color);
        div()
            .id("surface")
            .relative()
            .size(px(SIDE))
            .cursor_crosshair()
            .on_prepaint(cx.processor(|this, at: Bounds<Pixels>, _, _| this.picker.at = at))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    let at = event.position - this.picker.at.origin;
                    let part = surface.part(at.x / px(1.), at.y / px(1.));
                    this.press_color(field, part, event.position, cx);
                }),
            )
            .on_drag(Gesture::Pick(field), unseen)
            .child(canvas(|_, _, _| {}, paint).absolute().size_full())
            .when(surface == Surface::Wheel, |wheel| {
                let dark = black().opacity(1. - color.value);
                wheel.child(div().absolute().inset(px(1.)).rounded_full().bg(dark))
            })
            .when(surface == Surface::Ring, |ring| {
                let pure = solid(Hsv { saturation: 1., value: 1., ..color });
                let (across, down) = (color.saturation, 1. - color.value);
                ring.child(square(pure)).child(knob(x, y, 28., pure)).child(knob(
                    CORNER + across * SQUARE,
                    CORNER + down * SQUARE,
                    14.,
                    solid(color),
                ))
            })
            .when(surface != Surface::Ring, |plain| plain.child(knob(x, y, 18., solid(color))))
    }

    /// The color, written one way.
    fn row(&self, row: &Entity<InputState>, format: Format, cx: &Context<Self>) -> Div {
        let copied = self.picker.copied.as_ref().is_some_and(|(way, _)| *way == format);
        h_flex()
            .gap(px(6.))
            .child(
                div()
                    .w(px(46.))
                    .flex_none()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cx.theme().muted_foreground)
                    .child(format.name()),
            )
            .child(div().flex_1().min_w_0().child(Input::new(row).small().focus_bordered(false)))
            .child(
                Button::new(format.name())
                    .ghost()
                    .xsmall()
                    .icon(if copied { IconName::Check } else { IconName::Copy })
                    .tooltip("Copy")
                    .on_click(cx.listener(move |this, _, _, cx| this.copy_color(format, cx))),
            )
    }

    /// How bright the color is, from as bright as it gets to black.
    fn brightness(&self, field: Field, cx: &Context<Self>) -> impl IntoElement + use<> {
        const TRACK: f32 = 12.;
        let color = self.picker.color;
        let bright = linear_color_stop(solid(color.bright()), 0.);
        let track = linear_gradient(90., bright, linear_color_stop(black(), 1.));
        let along = KNOB / 2. + (1. - color.value) * (SIDE - KNOB);
        div()
            .id("brightness")
            .relative()
            .h(px(KNOB + 4.))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    this.press_color(field, Part::Value, event.position, cx);
                }),
            )
            .on_drag(Gesture::Pick(field), unseen)
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px((KNOB + 4. - TRACK) / 2.))
                    .h(px(TRACK))
                    .rounded_full()
                    .bg(track),
            )
            .child(knob(along, KNOB / 2. + 2., KNOB, solid(color)))
    }

    /// The color, beside those ManimGX has a name for.
    fn named(&self, field: Field, cx: &Context<Self>) -> Div {
        let border = cx.theme().border;
        let swatches = COLORS.iter().enumerate().map(|(nth, swatch)| {
            let on = swatch.rgb == self.picker.color.code();
            div()
                .id(nth)
                .size(px(17.))
                .rounded_sm()
                .border_1()
                .border_color(if on { cx.theme().foreground } else { border })
                .hover(|cell| cell.border_color(white()))
                .bg(rgb(swatch.rgb))
                .tooltip(move |window, cx| Tooltip::new(bare(swatch.source)).build(window, cx))
                .on_click(cx.listener(move |this, _, _, cx| this.write(field, swatch.source, cx)))
        });
        h_flex()
            .gap(px(10.))
            .items_start()
            .child(
                div()
                    .size(px(38.))
                    .flex_none()
                    .rounded(px(6.))
                    .border_1()
                    .border_color(border)
                    .bg(solid(self.picker.color)),
            )
            .child(
                h_flex()
                    .id("named")
                    .flex_1()
                    .flex_wrap()
                    .gap(px(4.))
                    .h(px(80.))
                    .overflow_y_scroll()
                    .children(swatches),
            )
    }
}

fn solid(color: Hsv) -> Hsla {
    let [r, g, b] = color.rgb();
    Rgba { r, g, b, a: 1. }.into()
}

/// From pale to pure across, and to black down.
fn square(pure: Hsla) -> Div {
    let shade = |angle, from, to| {
        let shade = linear_gradient(angle, linear_color_stop(from, 0.), linear_color_stop(to, 1.));
        div().absolute().size_full().rounded(px(4.)).bg(shade)
    };
    div()
        .absolute()
        .left(px(CORNER))
        .top(px(CORNER))
        .size(px(SQUARE))
        .rounded(px(4.))
        .bg(pure)
        .child(shade(90., white(), white().opacity(0.)))
        .child(shade(180., black().opacity(0.), black()))
}

fn knob(x: f32, y: f32, wide: f32, color: Hsla) -> Div {
    div()
        .absolute()
        .left(px(x - wide / 2.))
        .top(px(y - wide / 2.))
        .size(px(wide))
        .rounded_full()
        .border_2()
        .border_color(white())
        .bg(color)
        .shadow_md()
}

/// A line on the chart, around and back to where it begins.
fn outline(
    at: Bounds<Pixels>,
    mut line: impl Iterator<Item = (f32, f32)>,
    wide: f32,
    color: Hsla,
    window: &mut Window,
) {
    let mut path = PathBuilder::stroke(px(wide));
    if let Some(first) = line.next() {
        path.move_to(on_chart(at, first));
    }
    line.for_each(|to| path.line_to(on_chart(at, to)));
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}
