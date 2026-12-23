//! Everything ManimGX offers, as tables built into the program.

#[expect(clippy::approx_constant, reason = "an easing passes where it passes")]
mod data;
mod timeline;

pub use data::{COLORS, EASINGS, METHODS, NAMES, SHELF};
pub use timeline::{
    ACT, CAMERA, EASE, END, NAME, PARENT, POSE, SCENE, SETTINGS, START, TIME, VALUE,
};

/// What a name of ManimGX is, and so what dropping it on the project does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Mobject,
    Animation,
    Method,
    Call,
    Function,
    Query,
    Scene,
    Value,
    Constant,
}

/// How a parameter is edited.
#[derive(Debug, PartialEq, Eq)]
pub enum Type {
    Number,
    Angle,
    Integer,
    Bool,
    Color,
    Point,
    Text,
    /// The path of a file, or Python that stands for one.
    File,
    Easing,
    Object,
    Choice(&'static [&'static str]),
    Code,
}

/// A parameter: `default` is its Python source, `sample` what it needs to start with, if it must be given.
#[derive(Debug, PartialEq, Eq)]
pub struct Param {
    pub name: &'static str,
    pub kind: Type,
    pub default: &'static str,
    pub sample: &'static str,
    pub doc: &'static str,
    pub many: bool,
}

/// A class, function or method; `options` are the parameters it shares with others.
#[derive(Debug)]
pub struct Entry {
    pub name: &'static str,
    pub role: Role,
    pub section: &'static str,
    pub doc: &'static str,
    pub owner: &'static str,
    pub bases: &'static [&'static str],
    pub params: &'static [Param],
    pub options: &'static [&'static [Param]],
}

/// An easing, as source writes it (`m.smooth`), sampled evenly from 0 to 1.
pub struct Curve {
    pub source: &'static str,
    pub points: [f32; 25],
}

/// A named color, as source writes it (`m.RED`).
pub struct Swatch {
    pub source: &'static str,
    pub rgb: u32,
}

impl Entry {
    /// Its own parameters, then the shared ones it does not name itself.
    pub fn all_params(&'static self) -> impl Iterator<Item = &'static Param> {
        let shared = self.options.iter().flat_map(|group| group.iter());
        self.params
            .iter()
            .chain(shared.filter(|param| self.params.iter().all(|own| own.name != param.name)))
    }

    /// How many of its parameters are given by position: those up to one that takes many.
    pub fn positional(&self) -> usize {
        self.params.iter().position(|param| param.many).map_or(0, |at| at + 1)
    }

    /// Whether it acts on a layer: a method does, and an animation given one; a sound does not.
    pub fn takes_layer(&self) -> bool {
        self.role == Role::Method || self.params.iter().any(|param| param.sample.contains('$'))
    }

    /// Whether a method or a query is one of `class`, by itself or by inheritance.
    pub fn is_of(&self, class: &Self) -> bool {
        !self.owner.is_empty() && (self.owner == class.name || class.bases.contains(&self.owner))
    }
}

/// Whether a name has `query` in it, in any case.
pub fn alike(name: &str, query: &str) -> bool {
    let mut parts = name.as_bytes().windows(query.len().max(1));
    query.is_empty() || parts.any(|part| part.eq_ignore_ascii_case(query.as_bytes()))
}

/// A name without the module before it.
pub fn bare(source: &str) -> &str {
    source.strip_prefix("m.").unwrap_or(source)
}

impl Curve {
    /// The eased progress at `t`, from 0 to 1.
    pub fn at(&self, t: f32) -> f32 {
        let place = t.clamp(0., 1.) * (self.points.len() - 1) as f32;
        let from = place as usize;
        let to = (from + 1).min(self.points.len() - 1);
        self.points[from] + (self.points[to] - self.points[from]) * place.fract()
    }
}

/// The entry of a class or function, by its name or as source writes it (`m.Circle`).
pub fn find(name: &str) -> Option<&'static Entry> {
    let name = bare(name);
    NAMES.binary_search_by_key(&name, |entry| entry.name).ok().map(|at| &NAMES[at])
}

/// The method `name` as `class` has it.
pub fn method(class: &Entry, name: &str) -> Option<&'static Entry> {
    METHODS.iter().find(|entry| entry.name == name && entry.is_of(class))
}

/// The scene call `name`, a camera's written `camera.name`.
pub fn call(name: &str) -> Option<&'static Entry> {
    let name = name.trim_start_matches("camera.");
    METHODS.iter().find(|entry| entry.role == Role::Call && entry.name == name)
}

/// Every name but the methods, by kind, then section, then name.
pub fn shelf() -> impl Iterator<Item = &'static Entry> {
    SHELF.iter().map(|at| &NAMES[usize::from(*at)])
}

/// The easing source names (`m.smooth`), if it is one with a picture.
pub fn easing(source: &str) -> Option<&'static Curve> {
    EASINGS.iter().find(|curve| curve.source == source)
}
