//! What a shape or an animation of the library looks like, while the pointer is on it. ManimGX
//! draws it as it is asked for, and nothing of it is kept once the pointer is gone.

use super::{Studio, media::needs_file, player::Engine};
use crate::{
    catalog::{Entry, Role},
    config::{GLANCE, GLANCE_RATE, GLANCE_REST},
    project::Call,
};
use gpui_kit::{
    AnyView, App, AppContext, BorderStyle, Bounds, Context, DevicePixels, DynamicTexture,
    IntoElement, ParentElement, Render, Size, Styled, Task, WeakEntity, Window, black, canvas,
    component::{ActiveTheme, v_flex},
    div, outline, point,
    prelude::FluentBuilder,
    white,
};
use std::time::Duration;

/// The tooltip of something of the library, with its picture once there is one.
pub(super) struct Glance {
    doc: &'static str,
    /// Its frames one after another, the size of one, and which is in the texture.
    frames: Vec<u8>,
    size: Size<DevicePixels>,
    nth: usize,
    picture: Option<DynamicTexture>,
    /// Whether a picture is still to come.
    waits: bool,
    _clock: Option<Task<()>>,
}

/// The glance that was asked for last, by its number.
#[derive(Default)]
pub(super) struct Asked {
    number: u32,
    glance: Option<WeakEntity<Glance>>,
}

/// Whether there is something to see of an entry by itself.
pub(super) fn is_seen(entry: &'static Entry) -> bool {
    matches!(entry.role, Role::Mobject | Role::Animation) && !needs_file(entry)
}

impl Studio {
    /// Asks for the picture of an entry, and gives the tooltip it goes in.
    pub(super) fn glance(
        &mut self,
        entry: &'static Entry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyView {
        self.asked.number += 1;
        let waits = if let Engine::Live(link) = &mut self.player.engine {
            link.look(self.asked.number, Call(entry, "it")).is_ok()
        } else {
            false
        };
        let glance = cx.new(|cx| {
            cx.on_release_in(window, |this: &mut Glance, window, _| this.clear(window)).detach();
            Glance {
                doc: entry.doc,
                frames: Vec::new(),
                size: Size::default(),
                nth: 0,
                picture: None,
                waits,
                _clock: None,
            }
        });
        self.asked.glance = Some(glance.downgrade());
        glance.into()
    }

    /// Shows the frames of a glance, if the pointer is still there; none if it has no picture.
    pub(super) fn show_glance(
        &self,
        number: u32,
        size: Size<DevicePixels>,
        frames: &[u8],
        window: &mut Window,
        cx: &mut App,
    ) {
        let glance = self.asked.glance.as_ref().filter(|_| number == self.asked.number);
        if let Some(glance) = glance.and_then(WeakEntity::upgrade) {
            glance.update(cx, |glance, cx| glance.show(size, frames, window, cx));
        }
    }
}

impl Glance {
    fn show(
        &mut self,
        size: Size<DevicePixels>,
        frames: &[u8],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.waits = false;
        self.size = size;
        self.frames.extend_from_slice(frames);
        self.draw(0, window);
        if self.count() > 1 {
            self._clock = Some(cx.spawn_in(window, async move |this, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_millis(1000 / GLANCE_RATE)).await;
                    let next = this.update_in(cx, |this, window, cx| {
                        // it rests on its last frame before it goes around
                        this.draw((this.nth + 1) % (this.count() + GLANCE_REST), window);
                        cx.notify();
                    });
                    if next.is_err() {
                        return;
                    }
                }
            }));
        }
        cx.notify();
    }

    /// How many bytes a row has, and a frame.
    const fn strides(&self) -> (u32, usize) {
        let row = self.size.width.0.unsigned_abs() * 4;
        (row, row as usize * self.size.height.0.unsigned_abs() as usize)
    }

    fn count(&self) -> usize {
        self.frames.len() / self.strides().1.max(1)
    }

    /// Puts a frame in the texture.
    fn draw(&mut self, nth: usize, window: &mut Window) {
        self.nth = nth;
        let (row, frame) = self.strides();
        let from = nth.min(self.count().saturating_sub(1)) * frame;
        let Some(pixels) = self.frames.get(from..from + frame).filter(|all| !all.is_empty()) else {
            return;
        };
        if let Some(picture) = self.picture {
            let all = Bounds { origin: point(DevicePixels(0), DevicePixels(0)), size: self.size };
            if let Err(error) = window.update_dynamic_texture(picture, all, pixels, row) {
                eprintln!("a glance was not drawn: {error}");
            }
        } else {
            self.picture = window.create_dynamic_texture(self.size, pixels, row).ok();
        }
    }

    fn clear(&mut self, window: &mut Window) {
        if let Some(picture) = self.picture.take() {
            window.remove_dynamic_texture(picture);
        }
    }
}

impl Render for Glance {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let picture = self.picture;
        let paint = move |bounds, (), window: &mut Window, _: &mut App| {
            if let Some(picture) = picture
                && let Err(error) = window.paint_dynamic_texture(bounds, picture)
            {
                eprintln!("a glance was not painted: {error}");
            }
            window.paint_quad(outline(bounds, white().opacity(0.1), BorderStyle::Solid));
        };
        let theme = cx.theme();
        v_flex()
            .m_3()
            .p_2()
            .gap_2()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .text_xs()
            .shadow_md()
            // the room is there from the start, so that nothing moves as the picture comes
            .when(self.waits || picture.is_some(), |tip| {
                let room = div().w(GLANCE.width).h(GLANCE.height).bg(black());
                tip.child(room.child(canvas(|_, _, _| {}, paint).size_full()))
            })
            .child(div().w(GLANCE.width).child(self.doc))
    }
}
