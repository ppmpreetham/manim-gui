//! The project: a ManimGX scene file, which is the only copy of everything the editor shows.
//! Records are read from its source in place, and every edit replaces a piece of it.

mod draft;
mod edit;
mod field;
mod history;
mod keys;
mod phrase;
mod record;
mod script;
mod value;

pub use field::{Field, params, spell};
pub use keys::KeyPart;
pub use phrase::Call;
pub use record::{Key, Record, Verb};
pub use value::{HOLD, Number, Quoted, SMOOTH, Value, unquoted};

use crate::{
    catalog::SETTINGS,
    config::{RUNTIME, RUNTIME_FILE, SHORTEST},
};
use draft::put;
use history::History;
use script::Script;
use std::{fmt::Display, fs::write, io::Result, ops::Range, path::Path};

/// What a new project holds.
const TEMPLATE: &str = include_str!("project/template.py");

/// The source of a scene, and what each edit to it replaced.
pub struct Project {
    script: Script,
    history: History,
    /// A name or a value an edit is made with, kept to be filled again.
    word: String,
    revision: u32,
}

impl Default for Project {
    fn default() -> Self {
        Self::new(TEMPLATE.into())
    }
}

impl Project {
    pub fn new(source: String) -> Self {
        Self {
            script: Script::new(source),
            history: History::default(),
            word: String::default(),
            revision: 0,
        }
    }

    /// The project a file holds, if it is one: a scene with a `Timeline`. Its line ends and
    /// empty calls are written the one way that records are read.
    pub fn parse(source: &str) -> Option<Self> {
        let mut source = source.replace("\r\n", "\n").replace(")()\n", ")(\n        )\n");
        if !source.ends_with('\n') {
            source.push('\n');
        }
        source.contains("(Timeline, m.").then(|| Self::new(source))
    }

    /// The project, as a later revision than that of another it takes the place of.
    #[must_use]
    pub fn after(self, revision: u32) -> Self {
        Self { revision: revision + 1, ..self }
    }

    pub fn source(&self) -> &str {
        self.script.source()
    }

    /// Writes the project, and beside it the runtime it imports, so that it renders by itself.
    ///
    /// # Errors
    /// If either file cannot be written.
    pub fn save_to(&self, path: &Path) -> Result<()> {
        write(path, self.source())?;
        write(path.with_file_name(RUNTIME_FILE), RUNTIME)
    }

    /// Changes with every change of the source.
    pub const fn revision(&self) -> u32 {
        self.revision
    }

    /// How many records there are.
    pub const fn count(&self) -> usize {
        self.script.count()
    }

    pub fn records(&self) -> impl Iterator<Item = Record<'_>> {
        self.script.records()
    }

    pub fn record(&self, index: usize) -> Option<Record<'_>> {
        self.script.record(index)
    }

    /// The layers, each with its place among the records.
    pub fn layers(&self) -> impl DoubleEndedIterator<Item = (usize, Record<'_>)> {
        self.script.layers()
    }

    /// The layer a record is or acts on.
    pub fn layer_of(&self, index: usize) -> Option<usize> {
        self.script.layer_of(index)
    }

    /// What acts on a layer, or on the scene if there is none.
    pub fn acts(&self, layer: Option<usize>) -> impl Iterator<Item = (usize, Record<'_>)> {
        self.script.acts(layer)
    }

    /// The track that keys `prop` of `layer`, or of the camera if there is none.
    pub fn track(&self, layer: Option<usize>, prop: &str) -> Option<(usize, Record<'_>)> {
        self.script.track(layer, prop)
    }

    /// The record on a line of the source, counted from 1.
    pub fn on_line(&self, line: usize) -> Option<usize> {
        self.script.on_line(line)
    }

    /// Everything before the first record.
    pub fn settings(&self) -> &str {
        self.script.preamble()
    }

    // ── settings ──────────────────────────────────────────────────────────────

    /// The value of a setting: what the file says, or else its default.
    pub fn setting(&self, name: &str) -> &str {
        self.written(name).unwrap_or_else(|| {
            SETTINGS.iter().find(|param| param.name == name).map_or("", |param| param.default)
        })
    }

    /// The value of the line that begins with `name = `.
    fn written(&self, name: &str) -> Option<&str> {
        self.setting_at(name).map(|range| &self.script.source()[range])
    }

    pub fn duration(&self) -> f32 {
        self.setting("duration").parse().unwrap_or(5_f32).max(SHORTEST)
    }

    fn setting_at(&self, name: &str) -> Option<Range<usize>> {
        let mut lines = self.script.preamble().lines();
        let line = lines.find(|line| {
            line.trim_start().strip_prefix(name).is_some_and(|rest| rest.starts_with(" = "))
        })?;
        let end = line.as_ptr().addr() - self.script.source().as_ptr().addr() + line.len();
        let value = line.trim_start().len() - name.len() - " = ".len();
        Some(end - value..end)
    }

    /// Sets the value of a setting, on a line of its own if it has none yet.
    pub fn set_setting(&mut self, name: &str, value: impl Display) {
        if let Some(range) = self.setting_at(name) {
            return self.write(range, value);
        }
        let Some(class) = self.script.source().find("\nclass ") else { return };
        if name.starts_with("m.") {
            let at = self.script.source()[..class].trim_end().len();
            self.write(at..at, format_args!("\n{name} = {value}"));
        } else if let Some(colon) = self.script.source()[class..].find(":\n") {
            let at = class + colon + ":".len();
            self.write(at..at, format_args!("\n    {name} = {value}"));
        }
    }

    /// The scene class the project derives, by its name in ManimGX.
    pub fn scene(&self) -> &str {
        self.scene_at().map_or("Scene", |range| &self.script.source()[range])
    }

    fn scene_at(&self) -> Option<Range<usize>> {
        let from = self.script.source().find("(Timeline, m.")? + "(Timeline, m.".len();
        Some(from..from + self.script.source()[from..].find(')')?)
    }

    pub fn set_scene(&mut self, name: &str) {
        if let Some(range) = self.scene_at() {
            self.write(range, name);
        }
    }

    // ── history ───────────────────────────────────────────────────────────────

    /// Begins an edit that is undone on its own.
    pub fn begin(&mut self) {
        self.history.begin();
    }

    /// Becomes the same as another project, by one edit of what differs. Whether anything did.
    pub fn take_on(&mut self, other: &Self) -> bool {
        let (own, new) = (self.source(), other.source());
        if own == new {
            return false;
        }
        let same = own.bytes().zip(new.bytes()).take_while(|(a, b)| a == b).count();
        let start = own.floor_char_boundary(same);
        let (own, new) = (&own[start..], &new[start..]);
        let same = own.bytes().rev().zip(new.bytes().rev()).take_while(|(a, b)| a == b).count();
        let end = own.ceil_char_boundary(own.len() - same);
        let len = own.len();
        self.begin();
        self.history.draft().push_str(&new[..new.len() - (len - end)]);
        self.commit(start..start + end);
        true
    }

    /// Takes back what the present edit did, for a drag to do it again from where it began.
    pub fn rewind(&mut self) {
        self.script.change(|source| self.history.rewind(source));
        self.revision += 1;
    }

    pub fn undo(&mut self) -> bool {
        self.revision += 1;
        self.script.change(|source| self.history.undo(source))
    }

    pub fn redo(&mut self) -> bool {
        self.revision += 1;
        self.script.change(|source| self.history.redo(source))
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    fn write(&mut self, range: Range<usize>, value: impl Display) {
        put(self.history.draft(), format_args!("{value}"));
        self.commit(range);
    }

    /// Puts the draft in the place of `range`.
    fn commit(&mut self, range: Range<usize>) {
        self.script.change(|source| self.history.commit(source, range));
        self.revision += 1;
    }
}

#[cfg(test)]
mod coverage;
#[cfg(test)]
mod tests;
