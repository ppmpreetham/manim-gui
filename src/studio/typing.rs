//! Typing a value: one input serves every field, wherever the field is shown.

use super::{Studio, control::Slot, label::label};
use crate::{
    catalog::{COLORS, Swatch, Type, bare},
    project::{Field, Quoted, Value, unquoted},
};
use gpui_kit::{Context, SharedString, Window};
use std::fmt::{Display, Formatter, Result};

/// What is being typed, and whether as the source it is or as the text it says.
#[derive(Clone, Copy)]
pub(super) struct Editing {
    pub slot: Slot,
    raw: bool,
}

impl Studio {
    /// Opens a field to typing: its text as it reads, or its source.
    pub(super) fn start_typing(
        &mut self,
        slot: Slot,
        raw: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.commit(window, cx);
        let value = self.project.read(slot.field, self.player.time);
        let is_text = *self.project.kind_of(slot.field) == Type::Text;
        let quoted = if let (Value::Code(source), true) = (value, is_text) {
            unquoted(source)
        } else {
            None
        };
        let named = matches!(slot.field, Field::Name(_));
        let text = match (value, slot.axis) {
            (Value::Point(point), Some(axis)) => label(Value::Number(point[axis])),
            _ => quoted.filter(|_| !raw).map_or_else(|| label(value), SharedString::new),
        };
        self.editing = Some(Editing { slot, raw: raw || !is_text || quoted.is_none() || named });
        self.input.update(cx, |input, cx| {
            input.set_value(text, window, cx);
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        cx.notify();
    }

    pub(super) fn is_typing(&self, field: Field) -> bool {
        self.editing.is_some_and(|editing| editing.slot == Slot::from(field))
    }

    pub(super) fn type_source(
        &mut self,
        field: Field,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.start_typing(field.into(), true, window, cx);
    }

    /// Writes what was typed into its field.
    pub(super) fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Editing { slot, raw }) = self.editing.take() else { return };
        self.focus.focus(window, cx);
        let typed = self.input.read(cx).value();
        let time = self.player.time;
        let source = typed.trim();
        let value = match slot.axis {
            _ if !raw => Typed::Text(Quoted(&typed)),
            Some(_) => {
                let number = Value::Number(parsed(source));
                if slot.put(&self.project, time, number) != self.project.read(slot.field, time) {
                    self.project.begin();
                    self.put(slot, number);
                }
                return cx.notify();
            }
            None if *self.project.kind_of(slot.field) == Type::Color => Typed::Value(color(source)),
            None => Typed::Value(Value::Code(source)),
        };
        if raw && source.is_empty() {
            self.edit_field(slot.field, cx, |project, field, _| project.reset(field));
        } else if label(self.project.read(slot.field, time)) != label(&value) {
            self.write(slot.field, value, cx);
        }
        cx.notify();
    }
}

/// What was typed, as source: text in quotes, or a value.
enum Typed<'a> {
    Text(Quoted<'a>),
    Value(Value<'a>),
}

impl Display for Typed<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        match self {
            Self::Text(text) => text.fmt(f),
            Self::Value(value) => value.fmt(f),
        }
    }
}

fn parsed(text: &str) -> f32 {
    Value::from(text).number().unwrap_or_default()
}

/// A color as it is typed: a name or six digits need neither module nor quotes.
fn color(text: &str) -> Value<'_> {
    let named = |swatch: &&Swatch| bare(swatch.source).eq_ignore_ascii_case(text);
    if let Some(swatch) = COLORS.iter().find(named) {
        return Value::Code(swatch.source);
    }
    let digits = text.strip_prefix('#').unwrap_or(text);
    let rgb = u32::from_str_radix(digits, 16).ok().filter(|_| digits.len() == 6);
    rgb.map_or(Value::Code(text), Value::Color)
}
