//! What is selected: any number of records and keys. The last one picked is the main one, which
//! the inspector shows; what is done to it is done to the others too.

use super::Studio;
use crate::project::{Field, KeyPart, Project, Verb, params};
use gpui_kit::{Context, Modifiers};
use std::mem::{swap, take};

/// Something that is selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Selection {
    Project,
    Camera,
    Record(usize),
    Key(usize, usize),
}

impl Selection {
    /// The record it is, or has the key of.
    pub const fn record(self) -> Option<usize> {
        match self {
            Self::Record(at) | Self::Key(at, _) => Some(at),
            Self::Project | Self::Camera => None,
        }
    }

    /// Where it is in the source, a record before its keys; nothing for what is alone.
    const fn place(self) -> Option<(usize, usize)> {
        match self {
            Self::Record(at) => Some((at, 0)),
            Self::Key(at, nth) => Some((at, nth + 1)),
            Self::Project | Self::Camera => None,
        }
    }

    /// The field of this that is the same as `field` of `main`, if it has one.
    fn same(self, field: Field, main: Self, project: &Project) -> Option<Field> {
        if self == main {
            return Some(field);
        }
        let at = self.record()?;
        let record = project.record(at)?;
        match (field, self) {
            (Field::Arg(from, param), Self::Record(_)) if main == Self::Record(from) => {
                let mut own = params(&record);
                let like = own.find(|own| own.name == param.name && own.kind == param.kind)?;
                Some(Field::Arg(at, like))
            }
            (Field::Prop(Some(_), param), Self::Record(_)) if record.verb == Verb::Layer => {
                Some(Field::Prop(Some(at), param))
            }
            (Field::Start(_), Self::Record(_)) if record.verb != Verb::Track => {
                Some(Field::Start(at))
            }
            (Field::End(_), Self::Record(_)) if record.verb != Verb::Track => Some(Field::End(at)),
            (Field::Key(track, nth, part), Self::Key(_, own))
                if main == Self::Key(track, nth) && part != KeyPart::Time =>
            {
                Some(Field::Key(at, own, part))
            }
            _ => None,
        }
    }
}

/// Everything that is selected, the main one last.
#[derive(Default)]
pub(super) struct Chosen(Vec<Selection>);

impl Chosen {
    pub fn main(&self) -> Selection {
        self.0.last().copied().unwrap_or(Selection::Project)
    }

    pub const fn count(&self) -> usize {
        self.0.len()
    }

    pub fn has(&self, one: Selection) -> bool {
        self.0.contains(&one)
    }

    pub fn iter(&self) -> impl Iterator<Item = Selection> {
        self.0.iter().copied()
    }

    pub fn set(&mut self, only: Selection) {
        self.0.clear();
        self.0.push(only);
    }

    /// Selects one more, or the main one if it is selected already.
    pub fn add(&mut self, one: Selection) {
        self.0.retain(|own| own.place().is_some() && *own != one);
        self.0.push(one);
    }

    /// Selects one more, or no longer selects it.
    pub fn toggle(&mut self, one: Selection) {
        if self.has(one) {
            self.0.retain(|own| *own != one);
        } else {
            self.add(one);
        }
    }

    pub fn copy(&mut self, other: &Self) {
        self.0.clear();
        self.0.extend_from_slice(&other.0);
    }

    /// Forgets the records from `count` on, which are no longer there.
    pub fn keep_below(&mut self, count: usize) {
        self.0.retain(|own| own.record().is_none_or(|at| at < count));
    }

    /// Whether what is done to a layer that is selected is done to this along with it.
    fn is_carried(&self, own: Selection, project: &Project) -> bool {
        let Some(at) = own.record() else { return false };
        let by_layer = project.layer_of(at).filter(|layer| *layer != at);
        let by_track = matches!(own, Selection::Key(..)).then_some(at);
        by_layer.into_iter().chain(by_track).any(|by| self.has(Selection::Record(by)))
    }

    /// Changes everything that is selected, from the last to the first: what a change adds or
    /// removes is after what it changes, so those still to come are where they were. Tells of
    /// each whether a selected layer carries it.
    pub fn each(
        &mut self,
        project: &mut Project,
        mut change: impl FnMut(&mut Project, Selection, bool),
    ) {
        let mut done = (usize::MAX, 0);
        let next = |own: &Selection, done| Some((own.place().filter(|at| *at < done)?, *own));
        while let Some((place, own)) =
            self.0.iter().filter_map(|own| next(own, done)).max_by_key(|(place, _)| *place)
        {
            let count = project.count();
            change(project, own, self.is_carried(own, project));
            let grown = project.count().cast_signed() - count.cast_signed();
            for own in &mut self.0 {
                if let Selection::Record(at) | Selection::Key(at, _) = own
                    && *at > place.0
                {
                    *at = at.saturating_add_signed(grown);
                }
            }
            done = place;
        }
    }

    /// Changes a field of the main one, and the same field of the others.
    pub fn each_field(
        &mut self,
        project: &mut Project,
        field: Field,
        mut change: impl FnMut(&mut Project, Field),
    ) {
        let main = self.main();
        if self.count() < 2 {
            return change(project, field);
        }
        self.each(project, |project, own, _| {
            if let Some(field) = own.same(field, main, project) {
                change(project, field);
            }
        });
    }

    /// Copies the records that are selected, and selects the copies.
    pub fn duplicate(&mut self, project: &mut Project) {
        let count = project.count();
        for at in 0..count {
            let own = Selection::Record(at);
            if self.has(own)
                && !self.is_carried(own, project)
                && let Some(copy) = project.duplicate(at)
            {
                self.0.push(Selection::Record(copy));
            }
        }
        if project.count() > count {
            self.0.retain(|own| own.record().is_some_and(|at| at >= count));
        }
    }
}

impl Studio {
    pub(super) fn select(&mut self, selection: Selection, cx: &mut Context<Self>) {
        self.chosen.set(selection);
        cx.notify();
    }

    /// Selects what is pressed. One of several that are selected leaves the others so, for all of
    /// them to be dragged; with Ctrl or Shift it is one more, or one less.
    pub(super) fn press_on(&mut self, on: Selection, keys: Modifiers, cx: &mut Context<Self>) {
        if keys.secondary(cx) || keys.shift {
            self.chosen.toggle(on);
        } else if self.chosen.has(on) {
            self.chosen.add(on);
        } else {
            self.chosen.set(on);
        }
        cx.notify();
    }

    /// Selects only what was pressed, once it turns out not to have been dragged.
    pub(super) fn click_on(&mut self, on: Selection, keys: Modifiers, cx: &mut Context<Self>) {
        if self.chosen.count() > 1 && !keys.secondary(cx) && !keys.shift {
            self.select(on, cx);
        }
    }

    /// Selects the rows of the timeline from the main one to another.
    pub(super) fn select_to(&mut self, to: usize, cx: &mut Context<Self>) {
        let from = self.selected().unwrap_or(to);
        let row = |at| self.lanes().position(|lane| lane.record() == Some(at));
        let (Some(first), Some(last)) = (row(from), row(to)) else { return };
        let mut range = take(&mut self.before.chosen);
        range.0.clear();
        let rows = self.lanes().skip(first.min(last)).take(first.abs_diff(last) + 1);
        range.0.extend(rows.filter_map(|lane| lane.record()).map(Selection::Record));
        range.add(Selection::Record(from));
        swap(&mut self.chosen, &mut range);
        self.before.chosen = range;
        cx.notify();
    }

    pub(super) fn select_all(&mut self, cx: &mut Context<Self>) {
        self.chosen.0.clear();
        self.chosen.0.extend(self.project.layers().map(|(at, _)| Selection::Record(at)));
        cx.notify();
    }

    /// The main record that is selected, or whose key is.
    pub(super) fn selected(&self) -> Option<usize> {
        self.chosen.main().record()
    }

    /// The layer that is selected, or that what is selected acts on.
    pub(super) fn selected_layer(&self) -> Option<usize> {
        self.project.layer_of(self.selected()?)
    }

    /// The selected layers that can be changed in the picture, or the one that what is selected
    /// acts on. The main one is last.
    pub(super) fn held_layers(&self) -> impl Iterator<Item = usize> {
        let main = self.selected_layer();
        let others = self.chosen.iter().filter_map(|own| match own {
            Selection::Record(at) if self.project.layer_of(at) == Some(at) => Some(at),
            _ => None,
        });
        let layers = others.filter(move |at| Some(*at) != main).chain(main);
        layers.filter(|at| !self.project.record(*at).is_some_and(|layer| layer.is("locked")))
    }
}

#[cfg(test)]
mod tests {
    use super::{Chosen, Selection};
    use crate::{
        catalog::{POSE, find},
        project::{Field, Project, Value},
    };

    /// A square, a circle and a dot, with a clip on the circle.
    fn three() -> Project {
        let mut project = Project::default();
        let mut add = |name, layer| {
            project.add(find(name).expect("an entry"), layer, 1.0..3.0).expect("a place")
        };
        add("Square", None);
        let circle = add("Circle", None);
        add("Dot", None);
        assert_eq!(add("FadeIn", Some(circle)), 3);
        project
    }

    fn of(all: &[usize]) -> Chosen {
        Chosen(all.iter().map(|at| Selection::Record(*at)).collect())
    }

    #[test]
    fn one_edit_changes_the_field_of_all_and_they_stay_selected() {
        let (mut project, mut chosen) = (three(), of(&[2, 0, 1]));
        let before = project.source().len();
        project.begin();
        let scale = Field::Prop(Some(1), &POSE[1]);
        chosen.each_field(&mut project, scale, |project, own| project.write_field(own, 0., "2.0"));
        let names = chosen.iter().filter_map(|own| Some(project.record(own.record()?)?.name));
        assert!(names.eq(["dot", "square", "circle"]));
        for layer in chosen.iter().filter_map(Selection::record) {
            assert_eq!(project.read(Field::Prop(Some(layer), &POSE[1]), 0.), Value::Number(2.));
        }
        assert!(project.undo());
        assert_eq!(project.source().len(), before);
    }

    #[test]
    fn a_layer_carries_what_acts_on_it() {
        let (mut project, mut chosen) = (three(), of(&[1, 3]));
        chosen.each(&mut project, |project, own, carried| {
            if let (Selection::Record(at), false) = (own, carried) {
                project.shift(at, 1.);
            }
        });
        assert_eq!(project.record(1).expect("the circle").start, 2.);
        assert_eq!(project.record(3).expect("its clip").start, 2.);
    }

    #[test]
    fn several_are_removed_and_copied_at_once() {
        let (mut project, mut chosen) = (three(), of(&[0, 1]));
        chosen.duplicate(&mut project);
        let copies = chosen.iter().filter_map(|own| Some(project.record(own.record()?)?.name));
        assert!(copies.eq(["square_2", "circle_2"]));
        let mut chosen = of(&[3, 0, 1]);
        chosen.each(&mut project, |project, own, _| project.remove(own.record().unwrap_or(99)));
        assert!(project.layers().map(|(_, layer)| layer.name).eq(["dot", "square_2", "circle_2"]));
        assert_eq!(project.count(), 4);
    }

    #[test]
    fn picking_again_unpicks() {
        let mut chosen = of(&[]);
        assert_eq!(chosen.main(), Selection::Project);
        chosen.set(Selection::Camera);
        chosen.toggle(Selection::Record(1));
        chosen.toggle(Selection::Key(2, 0));
        assert!(chosen.iter().eq([Selection::Record(1), Selection::Key(2, 0)]));
        chosen.toggle(Selection::Record(1));
        assert!(chosen.iter().eq([Selection::Key(2, 0)]));
    }
}
