//! The edits of records: each writes a draft, and puts it in the place of a piece of the source.

use super::{
    Number, Project, Record, Verb,
    draft::{Draft, put},
    phrase::{FlagText, Onto, rename},
};
use crate::catalog::{Entry, Param, Role};
use std::{fmt::Display, mem::take, ops::Range};

impl Project {
    // ── records ───────────────────────────────────────────────────────────────

    /// Adds what a catalog entry makes: a layer, a clip or a method of `layer`, or a scene call.
    /// Returns its place among the records; nothing for what is only a value.
    pub fn add(
        &mut self,
        entry: &'static Entry,
        layer: Option<usize>,
        span: Range<f32>,
    ) -> Option<usize> {
        self.name_after(entry);
        let layer = self.script.name(layer);
        let (start, end) = (Number(span.start), Number(span.end));
        let draft = Draft::new(self.history.draft());
        let name = entry.name;
        let body = match entry.role {
            Role::Mobject => {
                draft.head(&self.word, "layer", format_args!("m.{name}, {start}, {end}"))
            }
            Role::Animation => draft.head("", "clip", format_args!("m.{name}, {start}, {end}")),
            Role::Method if span.is_empty() => {
                draft.head("", "modify", format_args!("{layer}.{name}"))
            }
            Role::Method => draft.head("", "act", format_args!("{layer}.{name}, {start}, {end}")),
            Role::Call if entry.owner == "Camera" => {
                draft.head("", "at", format_args!("self.camera.{name}, {start}"))
            }
            Role::Call => draft.head("", "at", format_args!("self.{name}, {start}")),
            _ => return None,
        };
        let positional = entry.positional();
        let needed = entry.params.iter().enumerate().filter(|(_, param)| !param.sample.is_empty());
        needed
            .fold(body, |body, (place, param)| {
                let sample = Onto(param.sample, layer);
                if place < positional {
                    body.item(sample)
                } else {
                    body.keyword(param.name, sample)
                }
            })
            .close();
        let at = match entry.role {
            Role::Method if span.is_empty() => self.end_of(layer),
            _ => self.end(),
        };
        self.commit(at..at);
        self.records().position(|record| record.span.start == at)
    }

    /// Leaves a free name for a layer of `entry` in the word buffer: `circle`, `circle_2`, …
    fn name_after(&mut self, entry: &Entry) {
        let mut name = take(&mut self.word);
        for number in 1..=self.records().count() + 1 {
            name.clear();
            for (at, letter) in entry.name.char_indices() {
                if at > 0
                    && letter.is_uppercase()
                    && !entry.name[..at].ends_with(char::is_uppercase)
                {
                    name.push('_');
                }
                name.push(letter.to_ascii_lowercase());
            }
            if number > 1 {
                put(&mut name, format_args!("_{number}"));
            }
            if self.records().all(|record| record.name != name) {
                break;
            }
        }
        self.word = name;
    }

    /// Where the records that make `layer` what it is at first end.
    pub(super) fn end_of(&self, layer: &str) -> usize {
        self.records()
            .filter(|record| {
                matches!(record.verb, Verb::Layer | Verb::Modify | Verb::Track)
                    && record.layer() == layer
            })
            .last()
            .map_or_else(|| self.end(), |record| record.span.end)
    }

    /// Where the records end.
    pub(super) fn end(&self) -> usize {
        self.records().last().map_or(self.script.source().len(), |record| record.span.end)
    }

    /// Removes a record, a layer with everything that acts on it.
    pub fn remove(&mut self, index: usize) {
        let Some(record) = self.script.record(index) else { return };
        if record.verb != Verb::Layer {
            return self.write(record.span, "");
        }
        self.word.clear();
        self.word.push_str(self.script.name(Some(index)));
        while let Some(span) =
            self.records().filter(|r| r.layer() == self.word).last().map(|r| r.span)
        {
            self.write(span, "");
        }
    }

    /// Copies a record, a layer with everything that acts on it, under a new name.
    pub fn duplicate(&mut self, index: usize) -> Option<usize> {
        let record = self.record(index)?;
        let at = self.end();
        if record.verb != Verb::Layer {
            let span = record.span;
            self.history.draft().push_str(&self.script.source()[span]);
            self.commit(at..at);
            return self.records().position(|record| record.span.start == at);
        }
        self.name_after(record.entry()?);
        let old = self.script.name(Some(index));
        let draft = self.history.draft();
        for record in self.script.records().filter(|record| record.layer() == old) {
            rename(draft, &self.script.source()[record.span], old, &self.word);
        }
        self.commit(at..at);
        self.records().position(|record| record.span.start == at)
    }

    /// Gives a layer another name, everywhere it is used.
    pub fn rename(&mut self, index: usize, name: &str) {
        let valid = name.chars().all(|c| c.is_alphanumeric() || c == '_')
            && name.starts_with(|c: char| c.is_alphabetic() || c == '_');
        let taken = self.records().any(|record| record.name == name);
        let from = self.records().next().map(|record| record.span.start);
        if let Some(from) = from.filter(|_| valid && !taken) {
            let old = self.script.name(Some(index));
            rename(self.history.draft(), &self.script.source()[from..], old, name);
            self.commit(from..self.script.source().len());
        }
    }

    /// Moves a layer, with what it is at first, before or after the one next to it.
    pub fn reorder(&mut self, index: usize, down: bool) -> Option<usize> {
        let (_, record) = self.layers().find(|(at, _)| *at == index)?;
        let own = record.span.start..self.end_of(record.name);
        let (_, other) = if down {
            self.layers().find(|(at, _)| *at > index)?
        } else {
            self.layers().take_while(|(at, _)| *at < index).last()?
        };
        let to = if down { self.end_of(other.name) } else { other.span.start };
        let (len, from) = (own.len(), if down { own.start } else { own.end });
        self.history.draft().push_str(&self.script.source()[own.start..own.end]);
        self.commit(to..to);
        self.write(from..from + len, "");
        let at = if down { to - len } else { to };
        self.records().position(|record| record.span.start == at)
    }

    /// Sets when a record starts and ends.
    pub fn set_span(&mut self, index: usize, start: f32, end: f32) {
        let Some(record) = self.record(index) else { return };
        let (head, timed) = (record.head, !matches!(record.verb, Verb::At));
        let place = |from: usize, nth: usize| {
            let text = &self.script.source()[from..head.end];
            text.match_indices(", ").nth(nth).map_or(head.end, |(at, _)| from + at)
        };
        let range = place(head.start, 0)..place(head.start, if timed { 2 } else { 1 });
        if timed {
            self.write(range, format_args!(", {}, {}", Number(start), Number(end)));
        } else {
            self.write(range, format_args!(", {}", Number(start)));
        }
    }

    /// Moves a record in time, a layer with everything that acts on it.
    pub fn shift(&mut self, index: usize, by: f32) {
        let Some(record) = self.record(index) else { return };
        if record.verb == Verb::Layer {
            let count = self.records().count();
            (0..count).filter(|at| *at != index).for_each(|at| {
                let owned = |r: &Record<'_>| r.layer() == self.script.name(Some(index));
                if self.record(at).as_ref().is_some_and(owned) {
                    self.shift_one(at, by);
                }
            });
        }
        self.shift_one(index, by);
    }

    fn shift_one(&mut self, index: usize, by: f32) {
        let Some(record) = self.record(index) else { return };
        if record.verb == Verb::Track {
            let animated = record.is_animated();
            (0..record.keys().count()).filter(|_| animated).for_each(|nth| {
                self.move_key(index, nth, by);
            });
        } else {
            self.set_span(index, record.start + by, record.end + by);
        }
    }

    /// Sets a flag of a record's head, or takes it out.
    pub fn set_flag(&mut self, index: usize, flag: &str, value: Option<&str>) {
        let Some(record) = self.record(index) else { return };
        let end = record.head.end;
        let range = record.flag(flag).map_or(end..end, |old| {
            let end = old.as_ptr().addr() - self.script.source().as_ptr().addr() + old.len();
            end - old.len() - flag.len() - ", =".len()..end
        });
        self.write(range, FlagText(flag, value));
    }

    // ── parameters ────────────────────────────────────────────────────────────

    /// Gives a parameter of a record a value.
    pub fn set_arg(&mut self, index: usize, param: &Param, value: impl Display) {
        let Some(record) = self.record(index) else { return };
        if let Some(item) = record.arg(param) {
            return self.write(item.at, value);
        }
        let end = record.body.end;
        Draft::item_into(self.history.draft(), format_args!("{}={value}", param.name));
        self.commit(end..end);
    }

    /// Puts a parameter back to what it is by itself.
    pub fn reset_arg(&mut self, index: usize, param: &Param) {
        let line = self.record(index).and_then(|record| record.arg(param)).map(|item| item.line);
        if let Some(line) = line.filter(|_| param.sample.is_empty()) {
            self.write(line.start - 1..line.end - 1, "");
        }
    }

    /// Adds a value given by position, before those given by name.
    pub fn push_arg(&mut self, index: usize, value: impl Display) {
        let Some(record) = self.record(index) else { return };
        let at = record.items().take_while(|item| item.key.is_none()).last();
        let at = at.map_or(record.body.start, |item| item.line.end - 1);
        Draft::item_into(self.history.draft(), value);
        self.commit(at..at);
    }

    /// Takes a line out of a record's body.
    pub fn remove_item(&mut self, index: usize, nth: usize) {
        if let Some(line) =
            self.record(index).and_then(|record| record.items().nth(nth)).map(|i| i.line)
        {
            self.write(line.start - 1..line.end - 1, "");
        }
    }

    /// Replaces the value of a line of a record's body.
    pub fn set_item(&mut self, index: usize, nth: usize, value: impl Display) {
        if let Some(at) =
            self.record(index).and_then(|record| record.items().nth(nth)).map(|i| i.at)
        {
            self.write(at, value);
        }
    }
}
