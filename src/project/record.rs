//! A project's records, read in place: each is a view into the source, and owns nothing.

use super::value::{HOLD, Value};
use crate::catalog::{self, Entry, Param};
use std::{iter::successors, ops::Range};

/// How far a record is indented, how it opens and how it closes.
pub(super) const INDENT: &str = "        ";
pub(super) const CLOSE: &str = "\n        )\n";

/// How near in time a key is the one meant, in seconds.
const KEY_REACH: f32 = 0.012;

/// What a record does: the method of `Timeline` it calls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verb {
    /// A mobject, with its span of time.
    Layer,
    /// A method called on a layer as it is made.
    Modify,
    /// An animation, with its span of time.
    Clip,
    /// A method animated over a span of time.
    Act,
    /// A method of the scene called at a time.
    At,
    /// The keyframes of a property.
    Track,
}

/// One record of the project: `name = self.verb(target, start, end, flags)(body)`.
#[derive(Debug)]
pub struct Record<'a> {
    pub verb: Verb,
    pub name: &'a str,
    pub target: &'a str,
    pub start: f32,
    pub end: f32,
    /// The property a track keys.
    pub prop: &'a str,
    pub flags: &'a str,
    pub(super) source: &'a str,
    pub(super) span: Range<usize>,
    pub(super) head: Range<usize>,
    pub(super) body: Range<usize>,
}

/// A line of a record's body: `key=value` or `value`.
#[derive(Debug)]
pub struct Item<'a> {
    pub key: Option<&'a str>,
    pub value: &'a str,
    pub(super) line: Range<usize>,
    pub(super) at: Range<usize>,
}

/// A keyframe: `(time, value, ease)`, the ease leading to the next one.
#[derive(Debug)]
pub struct Key<'a> {
    pub time: f32,
    pub value: &'a str,
    pub ease: &'a str,
    pub(super) line: Range<usize>,
}

/// Every record of `source`, in order; lines that are not records are passed over.
pub fn records(source: &str) -> impl Iterator<Item = Record<'_>> {
    successors(next_record(source, 0), |record| next_record(source, record.span.end))
}

/// The first record at `from` or after it.
pub fn next_record(source: &str, mut from: usize) -> Option<Record<'_>> {
    loop {
        let line = &source[from..from + source[from..].find('\n')?];
        if let Some(record) = parse(source, from, line) {
            return Some(record);
        }
        from += line.len() + 1;
    }
}

fn parse<'a>(source: &'a str, at: usize, line: &'a str) -> Option<Record<'a>> {
    let call = line.strip_prefix(INDENT)?.strip_suffix(")(")?;
    let (name, call) = call.split_once(" = ").unwrap_or(("", call));
    let (verb, head) = call.strip_prefix("self.")?.split_once('(')?;
    let verb = match verb {
        "layer" => Verb::Layer,
        "modify" => Verb::Modify,
        "clip" => Verb::Clip,
        "act" => Verb::Act,
        "at" => Verb::At,
        "track" => Verb::Track,
        _ => return None,
    };
    let (target, rest) = head.split_once(", ").unwrap_or((head, ""));
    let mut rest = rest;
    let mut time = || {
        let (first, others) = rest.split_once(", ").unwrap_or((rest, ""));
        first.parse().ok().inspect(|_: &f32| rest = others)
    };
    let start = time().unwrap_or(0.);
    let end = time().unwrap_or(start);
    let (prop, flags) = if verb == Verb::Track { (rest.trim_matches('"'), "") } else { ("", rest) };
    let head = at + line.len() - 2 - head.len()..at + line.len() - 2;
    let body = at + line.len()..at + source[at..].find(CLOSE)?;
    let span = at..body.end + CLOSE.len();
    Some(Record { verb, name, target, start, end, prop, flags, source, span, head, body })
}

impl<'a> Record<'a> {
    /// Its source.
    pub fn text(&self) -> &'a str {
        &self.source[self.span.start..self.span.end]
    }

    /// The lines of its body.
    pub fn items(&self) -> impl Iterator<Item = Item<'a>> + use<'a> {
        let mut at = self.body.start + 1;
        self.source[self.body.start..self.body.end].split('\n').skip(1).map(move |line| {
            let start = at;
            at += line.len() + 1;
            let text = line.trim_start().trim_end_matches(',');
            let key = text.split_once('=').filter(|(key, value)| {
                !value.starts_with('=') && key.chars().all(|c| c.is_alphanumeric() || c == '_')
            });
            let value = key.map_or(text, |(_, value)| value);
            let from = start + (value.as_ptr().addr() - line.as_ptr().addr());
            Item {
                key: key.map(|(key, _)| key),
                value,
                line: start..at,
                at: from..from + value.len(),
            }
        })
    }

    /// The keyframes of a track, as they are written.
    pub fn keys(&self) -> impl Iterator<Item = Key<'a>> + use<'a> {
        self.items().filter_map(|item| {
            let (time, rest) = item.value.strip_prefix('(')?.strip_suffix(')')?.split_once(", ")?;
            let (value, ease) = rest.rsplit_once(", ")?;
            Some(Key { time: time.parse().ok()?, value, ease, line: item.line })
        })
    }

    /// The layer it belongs to: the name it gives, or the first one it acts on.
    pub fn layer(&self) -> &'a str {
        match self.verb {
            Verb::Layer => self.name,
            Verb::Modify | Verb::Act | Verb::Track => owner(self.target).unwrap_or(""),
            Verb::Clip => self.items().find_map(|item| owner(item.value)).unwrap_or(""),
            Verb::At => "",
        }
    }

    /// What it calls, without the module or the layer it is called on.
    pub fn title(&self) -> &'a str {
        match self.verb {
            Verb::Track => self.prop,
            Verb::At => self.target.trim_start_matches("self."),
            _ => self.target.rsplit('.').next().unwrap_or(self.target),
        }
    }

    /// The value a flag of its head has.
    pub fn flag(&self, name: &str) -> Option<&'a str> {
        self.flags.split(", ").find_map(|flag| flag.strip_prefix(name)?.strip_prefix('='))
    }

    /// Whether a flag is on.
    pub fn is(&self, name: &str) -> bool {
        self.flag(name) == Some("True")
    }

    /// Its catalog entry; a method's depends on the class of the layer it is called on.
    pub fn entry(&self) -> Option<&'static Entry> {
        match self.verb {
            Verb::Layer | Verb::Clip => catalog::find(self.target),
            Verb::At => catalog::call(self.title()),
            Verb::Modify | Verb::Act => {
                let layer = records(self.source).find(|record| record.name == self.layer())?;
                catalog::method(layer.entry()?, self.title())
            }
            Verb::Track => None,
        }
    }

    /// The item that gives `param`, by keyword or by position.
    pub fn arg(&self, param: &Param) -> Option<Item<'a>> {
        self.items().find(|item| item.key == Some(param.name)).or_else(|| {
            let first = self.items().next().filter(|item| item.key.is_none());
            let place =
                first.and(self.entry())?.params.iter().position(|own| own.name == param.name)?;
            self.items().nth(place).filter(|item| item.key.is_none())
        })
    }

    /// Whether a track changes over time, and is not one value that holds.
    pub fn is_animated(&self) -> bool {
        let mut keys = self.keys();
        keys.next().is_some_and(|key| key.ease != HOLD) || keys.next().is_some()
    }

    /// The key of a track at a time, by its place.
    pub fn key_at(&self, time: f32) -> Option<usize> {
        self.keys().position(|key| (key.time - time).abs() < KEY_REACH)
    }

    /// A track's value at `time`, eased as ManimGX eases it.
    pub fn sample(&self, time: f32) -> Option<Value<'a>> {
        let after = self.keys().find(|key| key.time > time);
        let before = self.keys().take_while(|key| key.time <= time).last();
        Some(match (before, after) {
            (Some(from), Some(to)) => {
                let progress = (time - from.time) / (to.time - from.time);
                let eased = match catalog::easing(from.ease) {
                    Some(curve) => curve.at(progress),
                    None if from.ease == HOLD => 0.,
                    None => progress,
                };
                Value::from(from.value).mix(to.value.into(), eased)
            }
            (key, other) => key.or(other)?.value.into(),
        })
    }
}

/// The name a value begins with, inside any calls to ManimGX around it (`m.Create(circle[0])`).
fn owner(mut value: &str) -> Option<&str> {
    while value.starts_with("m.") {
        value = value.split_once('(')?.1;
    }
    let end = value.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(value.len());
    let name = &value[..end];
    let named = name.starts_with(|c: char| c.is_alphabetic() || c == '_');
    (named && !matches!(name, "self" | "np" | "lambda" | "True" | "False" | "None")).then_some(name)
}
