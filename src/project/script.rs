//! The source of a scene, with where its records are.

use super::{
    Verb,
    record::{Record, next_record, records},
};
use std::iter::successors;

/// Where a record begins, and what it belongs with, by place among the records.
struct Row {
    at: usize,
    /// Where the name of its layer is, and how long that is.
    name: (usize, usize),
    is_layer: bool,
    /// The layer it is or acts on.
    layer: Option<usize>,
    /// The next record that acts on the same layer; the first one, if it is the layer.
    next: Option<usize>,
}

/// The source, and an index that is made from it again after every change, so that no record is
/// looked for by reading those before it.
#[derive(Default)]
pub(super) struct Script {
    source: String,
    rows: Vec<Row>,
    /// The first record that acts on the scene.
    first: Option<usize>,
}

impl Script {
    pub fn new(source: String) -> Self {
        let mut script = Self::default();
        script.change(|own| *own = source);
        script
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    /// Changes the source; the only way to, as the index must follow.
    pub fn change<T>(&mut self, change: impl FnOnce(&mut String) -> T) -> T {
        let changed = change(&mut self.source);
        self.index();
        changed
    }

    /// Sorting the rows by name puts a layer right before what acts on it; then they go back.
    fn index(&mut self) {
        let Self { source, rows, first } = self;
        rows.clear();
        rows.extend(records(source).enumerate().map(|(place, record)| {
            let is_layer = record.verb == Verb::Layer;
            let name = if is_layer { record.name } else { record.layer() };
            let at = name.as_ptr().addr().saturating_sub(source.as_ptr().addr());
            let name = if name.is_empty() { (0, 0) } else { (at, name.len()) };
            Row { at: record.span.start, name, is_layer, layer: Some(place), next: None }
        }));
        let name = |row: &Row| &source[row.name.0..row.name.0 + row.name.1];
        rows.sort_unstable_by(|a, b| {
            name(a).cmp(name(b)).then(b.is_layer.cmp(&a.is_layer)).then(a.at.cmp(&b.at))
        });
        for group in rows.chunk_by_mut(|a, b| name(a) == name(b)) {
            let layer = group.first().filter(|row| row.is_layer).and_then(|row| row.layer);
            group.iter_mut().filter(|row| !row.is_layer).for_each(|row| row.layer = layer);
        }
        rows.sort_unstable_by_key(|row| row.at);
        *first = None;
        for place in (0..rows.len()).rev() {
            let Row { is_layer: false, layer, .. } = rows[place] else { continue };
            let next = layer.map_or(&mut *first, |layer| &mut rows[layer].next);
            rows[place].next = next.replace(place);
        }
    }

    pub const fn count(&self) -> usize {
        self.rows.len()
    }

    pub fn records(&self) -> impl Iterator<Item = Record<'_>> {
        self.rows.iter().filter_map(|row| next_record(&self.source, row.at))
    }

    pub fn record(&self, index: usize) -> Option<Record<'_>> {
        next_record(&self.source, self.rows.get(index)?.at)
    }

    /// The layers, each with its place among the records.
    pub fn layers(&self) -> impl DoubleEndedIterator<Item = (usize, Record<'_>)> {
        let layers = self.rows.iter().enumerate().filter(|(_, row)| row.is_layer);
        layers.filter_map(|(at, _)| Some((at, self.record(at)?)))
    }

    /// The layer a record is or acts on.
    pub fn layer_of(&self, index: usize) -> Option<usize> {
        self.rows.get(index)?.layer
    }

    /// What acts on a layer, or on the scene if there is none.
    pub fn acts(&self, layer: Option<usize>) -> impl Iterator<Item = (usize, Record<'_>)> {
        let next = |at: usize| self.rows.get(at)?.next;
        let acts = successors(layer.map_or(self.first, next), move |at| next(*at));
        acts.filter_map(|at| Some((at, self.record(at)?)))
    }

    /// The track that keys `prop` of `layer`, or of the camera if there is none.
    pub fn track(&self, layer: Option<usize>, prop: &str) -> Option<(usize, Record<'_>)> {
        self.acts(layer).find(|(_, record)| record.verb == Verb::Track && record.prop == prop)
    }

    /// The name of a layer, or nothing for the camera.
    pub fn name(&self, layer: Option<usize>) -> &str {
        layer.and_then(|at| self.record(at)).map_or("", |record| record.name)
    }

    /// The record on a line, counted from 1.
    pub fn on_line(&self, line: usize) -> Option<usize> {
        let before = self.source.split_inclusive('\n').take(line.checked_sub(1)?);
        let at = before.map(str::len).sum();
        let index = self.rows.partition_point(|row| row.at <= at).checked_sub(1)?;
        self.record(index)?.span.contains(&at).then_some(index)
    }

    /// Everything before the first record: the settings.
    pub fn preamble(&self) -> &str {
        self.rows.first().map_or(&self.source, |row| &self.source[..row.at])
    }
}
