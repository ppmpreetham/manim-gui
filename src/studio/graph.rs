//! The picture of an easing.

use super::Studio;
use gpui_kit::{
    App, BorderStyle, Bounds, Context, IntoElement, PathBuilder, Pixels, Styled, Window, canvas,
    component::ActiveTheme, outline, point, px,
};

/// A curve from 0 to 1, both ways.
pub(super) fn graph(points: &'static [f32], cx: &Context<Studio>) -> impl IntoElement + use<> {
    let (line, frame) = (cx.theme().yellow, cx.theme().border);
    let paint = move |bounds: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
        let inner = bounds.inset(px(20.));
        let place = |nth: usize, value: f32| {
            let across = nth as f32 / (points.len() - 1) as f32;
            point(
                inner.left() + inner.size.width * across,
                inner.bottom() - inner.size.height * value,
            )
        };
        let mut path = PathBuilder::stroke(px(2.));
        path.move_to(place(0, points[0]));
        points.iter().enumerate().skip(1).for_each(|(nth, value)| path.line_to(place(nth, *value)));
        window.paint_quad(outline(inner, frame, BorderStyle::Dashed));
        if let Ok(path) = path.build() {
            window.paint_path(path, line);
        }
    };
    canvas(|_, _, _| {}, paint).h(px(120.)).w_full()
}
