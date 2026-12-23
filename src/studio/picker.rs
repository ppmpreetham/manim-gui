//! The color picker, as in zopra-components: a surface to pick on, a slider, the color written
//! every way, and the colors of ManimGX. It writes to the field it is opened from, and one serves
//! all of them.

mod surface;
mod view;

use super::{Studio, gesture::Gesture, label::label};
use crate::{
    color::{Format, Hsv, Spelled, read},
    project::{Field, Value},
};
use gpui_kit::{
    AppContext, Bounds, ClipboardItem, Context, DynamicTexture, Entity, Pixels, Point,
    Subscription, Task, Window,
    component::input::{InputEvent, InputState},
    px,
};
use std::time::Duration;
use surface::Surface;

/// What of a color the pointer changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Part {
    Wheel,
    Ring,
    Square,
    Chart,
    Value,
}

/// How the picker is, whichever field it is open on.
pub(super) struct Picker {
    /// The color of the project, with the hue it was picked with.
    color: Hsv,
    /// Whether what was typed is beyond any screen.
    clipped: bool,
    surface: Surface,
    drawn: Option<(Surface, DynamicTexture)>,
    at: Bounds<Pixels>,
    /// What is picked, and for which field.
    part: Part,
    field: Field,
    rows: [Entity<InputState>; 4],
    copied: Option<(Format, Task<()>)>,
    _typing: [Subscription; 4],
}

impl Picker {
    pub fn new(window: &mut Window, cx: &mut Context<Studio>) -> Self {
        let rows = Format::ALL.map(|_| cx.new(|cx| InputState::new(window, cx)));
        let typing = rows.each_ref().map(|row| {
            cx.subscribe(row, |this, row, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.type_color(&row.read(cx).value(), cx);
                }
            })
        });
        Self {
            color: Hsv::WHITE,
            clipped: false,
            surface: Surface::Wheel,
            drawn: None,
            at: Bounds::default(),
            part: Part::Wheel,
            field: Field::Scene,
            rows,
            copied: None,
            _typing: typing,
        }
    }

    /// Takes on the color of the project, unless it is the one that was picked.
    fn follow(&mut self, value: Value<'_>) {
        if let Value::Color(code) = value
            && code != self.color.code()
        {
            self.color = Hsv::from_code(code, self.color.hue);
            self.clipped = false;
        }
    }

    /// Draws the surface, if another was drawn last.
    fn draw(&mut self, window: &mut Window) {
        if self.drawn.is_some_and(|(drawn, _)| drawn == self.surface) {
            return;
        }
        if let Some((_, texture)) = self.drawn.take() {
            window.remove_dynamic_texture(texture);
        }
        let (size, pixels) = self.surface.draw();
        let texture = window.create_dynamic_texture(size, &pixels, size.width.0.unsigned_abs() * 4);
        self.drawn = texture.ok().map(|texture| (self.surface, texture));
    }
}

impl Studio {
    /// Opens the picker on a field.
    pub(super) fn open_picker(
        &mut self,
        field: Field,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.picker.field = field;
        self.picker.draw(window);
        cx.notify();
    }

    /// Picks a part of the color where the pointer is.
    pub(super) fn pick_color(&mut self, field: Field, to: Point<Pixels>) {
        let at = to - self.picker.at.origin;
        self.picker.color = self.picker.part.pick(self.picker.color, at.x / px(1.), at.y / px(1.));
        self.picker.clipped = false;
        let color = Value::Color(self.picker.color.code());
        let now = self.player.time;
        self.chosen.each_field(&mut self.project, field, |project, own| {
            project.write_field(own, now, color);
        });
    }

    /// Begins to pick, which the drag that may follow goes on with.
    fn press_color(&mut self, field: Field, part: Part, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.before.chosen.copy(&self.chosen);
        self.before.is_saved = !self.is_unsaved();
        self.project.begin();
        self.drag = Some(Gesture::Pick(field));
        self.picker.part = part;
        self.pick_color(field, at);
        cx.notify();
    }

    fn type_color(&mut self, text: &str, cx: &mut Context<Self>) {
        // the picker writes in its inputs too, and what it writes is the color already
        if Format::ALL.iter().any(|way| *label(Spelled(self.picker.color, *way)) == *text) {
            return;
        }
        if let Some((color, clipped)) = read(text, self.picker.color.hue) {
            self.picker.color = color;
            self.picker.clipped = clipped;
            self.write(self.picker.field, Value::Color(color.code()), cx);
        }
    }

    fn copy_color(&mut self, format: Format, cx: &mut Context<Self>) {
        let text = Spelled(self.picker.color, format).to_string();
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        let forget = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(1200)).await;
            // nothing is left to forget if the editor is gone
            let _ = this.update(cx, |this, cx| {
                this.picker.copied = None;
                cx.notify();
            });
        });
        self.picker.copied = Some((format, forget));
        cx.notify();
    }
}
