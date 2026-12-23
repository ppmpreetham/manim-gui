//! A value of the project that can be edited. Every control shows one, and every gesture, menu
//! and drop changes one, through the same `read` and `write`.

use super::{HOLD, Key, KeyPart, Project, Record, SMOOTH, Value, Verb, draft::put};
use crate::catalog::{
    ACT, CAMERA, EASE, END, NAME, PARENT, POSE, Param, SCENE, START, TIME, Type, VALUE,
};

use std::{
    fmt::{Display, Result, Write},
    mem::take,
};

/// Where in the project a value is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Field {
    /// A line of the project's settings.
    Setting(&'static Param),
    /// The class of scene the project is.
    Scene,
    /// A parameter of what a record makes or calls.
    Arg(usize, &'static Param),
    /// A line of a record's body, of the parameter that takes many.
    Item(usize, usize, &'static Param),
    /// A property of a layer's pose, or of the camera.
    Prop(Option<usize>, &'static Param),
    /// A part of a key of a track.
    Key(usize, usize, KeyPart),
    Name(usize),
    Parent(usize),
    Start(usize),
    End(usize),
}

impl Field {
    /// What describes the value: its name, its type and what it does.
    pub fn param(self) -> &'static Param {
        match self {
            Self::Setting(param)
            | Self::Arg(_, param)
            | Self::Item(_, _, param)
            | Self::Prop(_, param) => param,
            Self::Scene => &SCENE,
            Self::Key(_, _, KeyPart::Time) => &TIME,
            Self::Key(_, _, KeyPart::Value) => &VALUE,
            Self::Key(_, _, KeyPart::Ease) => &EASE,
            Self::Name(_) => &NAME,
            Self::Parent(_) => &PARENT,
            Self::Start(_) => &START,
            Self::End(_) => &END,
        }
    }
}

impl Project {
    /// The layer and the property a field is, if it can be keyed.
    fn keyable(&self, field: Field) -> Option<(Option<usize>, &'static str)> {
        match field {
            Field::Prop(layer, param) => Some((layer, param.name)),
            Field::Arg(at, param) if self.record(at)?.verb == Verb::Layer && !param.many => {
                Some((Some(at), param.name))
            }
            _ => None,
        }
    }

    /// Whether a field can have keyframes.
    pub fn can_key(&self, field: Field) -> bool {
        self.keyable(field).is_some()
    }

    /// The track that animates a field.
    pub fn track_of(&self, field: Field) -> Option<(usize, Record<'_>)> {
        let (layer, prop) = self.keyable(field)?;
        self.track(layer, prop)
    }

    /// The type of a field's value; a key's is that of the property it is for.
    pub fn kind_of(&self, field: Field) -> &'static Type {
        let keyed = |track: usize| {
            let (layer, prop) = self.owner(track)?;
            let own = if layer.is_some() { &POSE[..] } else { &CAMERA[..] };
            own.iter().find(|param| param.name == prop).or_else(|| {
                self.record(layer?)?.entry()?.all_params().find(|param| param.name == prop)
            })
        };
        match field {
            Field::Key(track, _, KeyPart::Value) => {
                keyed(track).map_or(&Type::Code, |param| &param.kind)
            }
            _ => &field.param().kind,
        }
    }

    /// The layer a track is of, or none for the camera, and the property it keys.
    pub fn owner(&self, track: usize) -> Option<(Option<usize>, &str)> {
        let record = self.record(track)?;
        Some((self.layer_of(track), record.prop))
    }

    /// The value of a field at a time; nothing if it is not given.
    pub fn given(&self, field: Field, time: f32) -> Option<Value<'_>> {
        if let Some((_, track)) = self.track_of(field) {
            return track.sample(time);
        }
        let key = |track, nth| self.record(track)?.keys().nth(nth);
        Some(match field {
            Field::Setting(param) => self.written(param.name)?.into(),
            Field::Scene => Value::Code(self.scene()),
            Field::Arg(at, param) => self.record(at)?.arg(param)?.value.into(),
            Field::Item(at, nth, _) => self.record(at)?.items().nth(nth)?.value.into(),
            Field::Prop(..) => return None,
            Field::Key(track, nth, part) => part_of(&key(track, nth)?, part),
            Field::Name(at) => Value::Code(self.record(at)?.name),
            Field::Parent(at) => Value::Code(self.record(at)?.flag("parent")?),
            Field::Start(at) => Value::Number(self.record(at)?.start),
            Field::End(at) => Value::Number(self.record(at)?.end),
        })
    }

    /// The value of a field at a time, or the one it starts from.
    pub fn read(&self, field: Field, time: f32) -> Value<'_> {
        self.given(field, time).unwrap_or_else(|| starting(field.param()).into())
    }

    /// Gives a field a value, written as source; at a time, if the field is animated.
    pub fn write_field(&mut self, field: Field, time: f32, value: impl Display) {
        self.write_with(field, time, |_, out| write!(out, "{value}"));
    }

    /// Gives a field a value that `spell` writes, with the project at hand.
    pub fn write_with(
        &mut self,
        field: Field,
        time: f32,
        spell: impl FnOnce(&Self, &mut String) -> Result,
    ) {
        let mut value = take(&mut self.word);
        value.clear();
        if spell(self, &mut value).is_ok() {
            self.write_source(field, time, &value);
        }
        self.word = value;
    }

    fn write_source(&mut self, field: Field, time: f32, value: &str) {
        if let Some((layer, prop)) = self.keyable(field)
            && (matches!(field, Field::Prop(..)) || self.track(layer, prop).is_some())
        {
            return self.set_prop(layer, prop, time, value);
        }
        let number = Value::from(value).number();
        match field {
            Field::Setting(param) => self.set_setting(param.name, value),
            Field::Scene => self.set_scene(value),
            Field::Arg(at, param) => self.set_arg(at, param, value),
            Field::Item(at, nth, _) => self.set_item(at, nth, value),
            Field::Prop(..) => {}
            Field::Key(track, nth, part) => self.edit_key(track, nth, part, value),
            Field::Name(at) => self.rename(at, value),
            Field::Parent(at) => self.set_flag(at, "parent", (value != HOLD).then_some(value)),
            Field::Start(at) | Field::End(at) => {
                let Some((record, to)) = self.record(at).zip(number) else { return };
                let (start, end) = (record.start, record.end);
                if matches!(field, Field::Start(_)) {
                    self.set_span(at, to.max(0.), end.max(to));
                } else {
                    self.set_span(at, start.min(to).max(0.), to.max(0.));
                }
            }
        }
    }

    /// Adds a key of a field at a time, or removes the one that is there.
    pub fn toggle_field_key(&mut self, field: Field, time: f32) {
        let Some((layer, prop)) = self.keyable(field) else { return };
        let mut value = take(&mut self.word);
        value.clear();
        put(&mut value, format_args!("{}", self.read(field, time)));
        self.toggle_key(layer, prop, time, &value);
        self.word = value;
    }

    /// Puts a field back to its default: its track goes, or the line that gives it.
    pub fn reset(&mut self, field: Field) {
        if let Some((track, _)) = self.track_of(field) {
            return self.remove(track);
        }
        match field {
            Field::Arg(at, param) => self.reset_arg(at, param),
            Field::Item(at, nth, _) => self.remove_item(at, nth),
            Field::Parent(at) => self.set_flag(at, "parent", None),
            Field::Setting(param) => self.set_setting(param.name, param.default),
            Field::Key(track, nth, KeyPart::Ease) => {
                self.edit_key(track, nth, KeyPart::Ease, SMOOTH)
            }
            Field::Scene
            | Field::Prop(..)
            | Field::Key(..)
            | Field::Name(_)
            | Field::Start(_)
            | Field::End(_) => {}
        }
    }

    /// The name of the layer at a place among the records.
    pub fn name(&self, layer: usize) -> &str {
        self.script.name(Some(layer))
    }
}

/// Every parameter a record can be given.
pub fn params(record: &Record<'_>) -> impl Iterator<Item = &'static Param> + use<> {
    let timed = if record.verb == Verb::Act { &ACT[..] } else { &[] };
    timed.iter().chain(record.entry().into_iter().flat_map(|entry| entry.all_params()))
}

fn part_of<'a>(key: &Key<'a>, part: KeyPart) -> Value<'a> {
    match part {
        KeyPart::Time => Value::Number(key.time),
        KeyPart::Value => key.value.into(),
        KeyPart::Ease => Value::Code(key.ease),
    }
}

/// The value a control shows and starts from while its parameter is not given.
fn starting(param: &Param) -> &'static str {
    if !matches!(param.default, "" | "None") {
        return param.default;
    }
    match param.kind {
        Type::Number => "1.0",
        Type::Angle => "0.0",
        Type::Integer => "1",
        Type::Bool => "False",
        Type::Color => "m.WHITE",
        Type::Point => "m.ORIGIN",
        Type::Text => "\"\"",
        Type::Easing => SMOOTH,
        Type::Choice(choices) => choices.first().copied().unwrap_or(HOLD),
        Type::Object | Type::File | Type::Code => HOLD,
    }
}

/// A number as a type spells it.
pub fn spell(kind: &Type, number: f32) -> Value<'static> {
    if *kind == Type::Integer { Value::Whole(number.round()) } else { Value::Number(number) }
}
