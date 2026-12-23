//! What can be dragged into a project, and what it does where it is dropped.

use super::{Selection, Studio, library::Shelf, media::needs_file};
use crate::{
    catalog::{COLORS, Curve, EASINGS, Entry, METHODS, Role, Swatch, Type, bare, shelf},
    config::CLIP_LENGTH,
    project::{Call, Field, KeyPart, Verb, params},
};
use gpui_kit::{
    App, AppContext, Context, Entity, IntoElement, ParentElement, Pixels, Point, Render,
    SharedString, Styled, Window,
    component::{ActiveTheme, notification::Notification},
    div,
};
use std::{fmt::Write, ops::Range};

/// Something of the library, or a layer of the project.
#[derive(Clone, Copy)]
pub(super) enum Goods {
    Entry(&'static Entry),
    Easing(&'static Curve),
    Color(&'static Swatch),
    Layer(usize),
}

impl Goods {
    pub fn all() -> impl Iterator<Item = Self> {
        let easings = EASINGS.iter().map(Self::Easing);
        let colors = COLORS.iter().map(Self::Color);
        shelf().chain(METHODS).map(Self::Entry).chain(easings).chain(colors)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Entry(entry) => entry.name,
            Self::Easing(curve) => bare(curve.source),
            Self::Color(swatch) => bare(swatch.source),
            Self::Layer(_) => "layer",
        }
    }

    pub const fn doc(self) -> &'static str {
        match self {
            Self::Entry(entry) => entry.doc,
            Self::Easing(_) => "Drop it on a rate function, or on a key's ease.",
            Self::Color(_) => "Drop it on a color, or on a layer in the picture.",
            Self::Layer(_) => "",
        }
    }

    /// The heading it is listed under: its section, or the class a method is of.
    pub const fn section(self) -> &'static str {
        match self {
            Self::Entry(entry) if entry.owner.is_empty() => entry.section,
            Self::Entry(entry) => entry.owner,
            Self::Easing(_) => "easings",
            Self::Color(_) => "colors",
            Self::Layer(_) => "",
        }
    }

    pub const fn shelf(self) -> Shelf {
        match self {
            Self::Entry(entry) => match entry.role {
                Role::Mobject => Shelf::Shapes,
                Role::Animation => Shelf::Animations,
                Role::Method => Shelf::Methods,
                Role::Call | Role::Scene => Shelf::Scene,
                Role::Function | Role::Query | Role::Value | Role::Constant => Shelf::Values,
            },
            Self::Easing(_) => Shelf::Easings,
            Self::Color(_) | Self::Layer(_) => Shelf::Colors,
        }
    }

    /// Whether a parameter of a kind can be this; anything else is for the layer it is dropped on.
    const fn fits(self, kind: &Type) -> bool {
        let open = matches!(kind, Type::Object | Type::Code | Type::File);
        match self {
            Self::Entry(entry) => match entry.role {
                Role::Method | Role::Call | Role::Scene => false,
                Role::Mobject | Role::Animation => open,
                Role::Function | Role::Query | Role::Value | Role::Constant => true,
            },
            Self::Easing(_) => open || matches!(kind, Type::Easing),
            Self::Color(_) => open || matches!(kind, Type::Color),
            Self::Layer(_) => open,
        }
    }

    /// Whether its name has `query` in it, in any case.
    pub fn matches(self, query: &str) -> bool {
        let mut parts = self.name().as_bytes().windows(query.len().max(1));
        query.is_empty() || parts.any(|part| part.eq_ignore_ascii_case(query.as_bytes()))
    }
}

/// What follows the pointer while something is dragged.
pub(super) struct Label(SharedString);

impl Label {
    pub fn of(goods: &Goods, _: Point<Pixels>, _: &mut Window, cx: &mut App) -> Entity<Self> {
        let name = goods.name().into();
        cx.new(|_| Self(name))
    }
}

impl Render for Label {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_3()
            .py_1()
            .rounded(cx.theme().radius)
            .bg(cx.theme().primary)
            .text_color(cx.theme().primary_foreground)
            .text_sm()
            .shadow_md()
            .child(SharedString::new(&*self.0))
    }
}

impl Studio {
    /// Uses something of the library where it makes sense: on the selected layer, at the playhead.
    pub(super) fn use_goods(&mut self, goods: Goods, window: &mut Window, cx: &mut Context<Self>) {
        self.drop_at(goods, self.selected_layer(), self.player.time, window, cx);
    }

    /// Drops something at a time of the timeline, on a layer if there is one there.
    pub(super) fn drop_at(
        &mut self,
        goods: Goods,
        layer: Option<usize>,
        time: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let layer = layer.or_else(|| self.selected_layer());
        let layer = layer.or_else(|| self.project.layers().last().map(|(at, _)| at));
        match goods {
            Goods::Entry(entry) => self.add(entry, layer, time, window, cx),
            Goods::Color(swatch) => self.paint(layer, swatch.source, window, cx),
            Goods::Easing(curve) => self.ease(curve.source, window, cx),
            Goods::Layer(from) => {
                if let Some(to) = layer {
                    self.restack(from, to, cx);
                }
            }
        }
    }

    fn add(
        &mut self,
        entry: &'static Entry,
        layer: Option<usize>,
        time: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let hint = match entry.role {
            Role::Scene => {
                return self.write(Field::Scene, entry.name, cx);
            }
            Role::Function | Role::Query | Role::Value | Role::Constant => {
                Some("Drag it onto a parameter to use it there.")
            }
            Role::Mobject if needs_file(entry) => return self.browse(None, window, cx),
            Role::Animation | Role::Method if layer.is_none() && entry.takes_layer() => {
                Some("Add a shape first.")
            }
            Role::Method if !self.has_method(layer, entry) => Some("The layer has no such method."),
            _ => None,
        };
        if let Some(hint) = hint {
            return self.report(Notification::info(hint), window, cx);
        }
        let end =
            if entry.role == Role::Mobject { self.project.duration() } else { time + CLIP_LENGTH };
        self.insert(entry, layer, time..end.max(time + CLIP_LENGTH), cx);
    }

    /// Adds what an entry makes and selects it.
    pub(super) fn insert(
        &mut self,
        entry: &'static Entry,
        layer: Option<usize>,
        span: Range<f32>,
        cx: &mut Context<Self>,
    ) -> Option<usize> {
        let mut added = None;
        self.edit(cx, |project, _| added = project.add(entry, layer, span));
        self.selection = Selection::Record(added?);
        added
    }

    pub(super) fn has_method(&self, layer: Option<usize>, method: &Entry) -> bool {
        let class = layer.and_then(|at| self.project.record(at)?.entry());
        class.is_some_and(|class| method.is_of(class))
    }

    /// Colors a layer, if its class has a color.
    fn paint(
        &mut self,
        layer: Option<usize>,
        color: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let class = layer.and_then(|at| self.project.record(at)?.entry());
        let param = class.and_then(|class| class.all_params().find(|param| param.name == "color"));
        match layer.zip(param) {
            Some((at, param)) => self.write(Field::Arg(at, param), color, cx),
            None => self.report(Notification::info("That has no color to set."), window, cx),
        }
    }

    /// Eases what is selected: a key, or a clip that has a rate function.
    fn ease(&mut self, easing: &str, window: &mut Window, cx: &mut Context<Self>) {
        match self.easing_field() {
            Some(field) => self.write(field, easing, cx),
            None => self.report(Notification::info("Select a key or a clip to ease."), window, cx),
        }
    }

    /// Moves a layer to the place of another in the stack.
    fn restack(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        let mut at = from;
        self.edit(cx, |project, _| {
            let steps =
                project.layers().filter(|(layer, _)| (from.min(to)..from.max(to)).contains(layer));
            for _ in 0..steps.count() {
                at = project.reorder(at, from < to).unwrap_or(at);
            }
        });
        self.select(Selection::Record(at), cx);
    }

    /// Drops something on a field: its name, or a call of it, becomes the value if that fits.
    pub(super) fn drop_on(
        &mut self,
        goods: Goods,
        field: Field,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !goods.fits(self.project.kind_of(field)) {
            return self.drop_on_layer(goods, window, cx);
        }
        let layer = self.selected_layer();
        self.edit(cx, |project, time| {
            project.write_with(field, time, |project, out| match goods {
                Goods::Entry(entry) => {
                    write!(out, "{}", Call(entry, layer.map_or("", |at| project.name(at))))
                }
                Goods::Easing(curve) => out.write_str(curve.source),
                Goods::Color(swatch) => out.write_str(swatch.source),
                Goods::Layer(at) => out.write_str(project.name(at)),
            });
        });
    }

    /// Drops something on the inspector: a method there makes the layer what it is from the start.
    pub(super) fn drop_on_layer(
        &mut self,
        goods: Goods,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let layer = self.selected_layer();
        match goods {
            Goods::Entry(entry) if entry.role == Role::Method && self.has_method(layer, entry) => {
                self.insert(entry, layer, 0.0..0.0, cx);
                self.selection = layer.map_or(Selection::Project, Selection::Record);
            }
            _ => self.use_goods(goods, window, cx),
        }
    }

    /// The easing of what is selected.
    pub(super) fn easing_field(&self) -> Option<Field> {
        match self.selection {
            Selection::Key(track, nth) => Some(Field::Key(track, nth, KeyPart::Ease)),
            Selection::Record(at) => {
                let record = self
                    .project
                    .record(at)
                    .filter(|record| matches!(record.verb, Verb::Clip | Verb::Act))?;
                let param = params(&record).find(|param| param.kind == Type::Easing)?;
                Some(Field::Arg(at, param))
            }
            Selection::Project | Selection::Camera => None,
        }
    }
}
