//! Which rows the timeline has.

use super::Studio;
use crate::project::{Project, Record, Verb};
use std::iter::once;

/// A row of the timeline.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Lane {
    Camera,
    /// A record, and whether it is under a layer.
    Record(usize, bool),
}

impl Lane {
    pub const fn record(self) -> Option<usize> {
        match self {
            Self::Camera => None,
            Self::Record(at, _) => Some(at),
        }
    }
}

impl Studio {
    /// The rows of the timeline: the camera with what the scene is told, then the layers from front
    /// to back, each with what acts on it. A value that holds for all time has no row.
    pub(super) fn lanes(&self) -> impl Iterator<Item = Lane> {
        let only = self.compact.then(|| self.selected_layer().unwrap_or(usize::MAX));
        let layers = self.project.layers().rev().flat_map(move |(at, _)| {
            let open = only.is_none_or(|only| only == at);
            let acts = open.then(|| acts_on(&self.project, Some(at)));
            once(Lane::Record(at, false)).chain(acts.into_iter().flatten())
        });
        once(Lane::Camera).chain(acts_on(&self.project, None)).chain(layers)
    }
}

/// The rows of what acts on a layer, or on the scene.
fn acts_on(project: &Project, layer: Option<usize>) -> impl Iterator<Item = Lane> {
    let shown = |record: &Record<'_>| record.verb != Verb::Track || record.is_animated();
    project
        .acts(layer)
        .filter(move |(_, record)| shown(record))
        .map(|(at, _)| Lane::Record(at, true))
}
