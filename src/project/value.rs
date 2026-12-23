//! Values as the editor understands them: read from Python source, blended, and written back.

use crate::catalog::{COLORS, Role, find};
use std::fmt::{Display, Formatter, Result};

/// A parameter's value; what the editor has no control for stays source.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value<'a> {
    Number(f32),
    /// A number written without a point.
    Whole(f32),
    Point([f32; 3]),
    Color(u32),
    Code(&'a str),
}

/// The easing of a key whose value holds until the next one.
pub const HOLD: &str = "None";
/// The easing a new key has.
pub const SMOOTH: &str = "m.smooth";

/// A number as source: rounded to a thousandth, always with a point.
pub struct Number(pub f32);

/// Text as a Python string; one with a backslash is raw, so that it stays as it was typed.
pub struct Quoted<'a>(pub &'a str);

impl Display for Quoted<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        let raw = if self.0.contains('\\') { "r" } else { "" };
        match (self.0.contains('"'), self.0.contains('\'')) {
            (false, _) => write!(f, "{raw}\"{}\"", self.0),
            (_, false) => write!(f, "{raw}'{}'", self.0),
            _ => write!(f, "{:?}", self.0),
        }
    }
}

/// The text a plain string of source says, if that is all the source is.
pub fn unquoted(source: &str) -> Option<&str> {
    let raw = source.strip_prefix('r');
    let quoted = raw.unwrap_or(source);
    let quote = quoted.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let text = quoted.strip_prefix(quote)?.strip_suffix(quote)?;
    (!text.contains(quote) && (raw.is_some() || !text.contains('\\'))).then_some(text)
}

impl Display for Number {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        write!(f, "{:?}", (self.0 * 1000.).round() / 1000. + 0.)
    }
}

impl Display for Value<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        match self {
            Self::Number(number) => Number(*number).fmt(f),
            Self::Whole(number) => write!(f, "{number:.0}"),
            Self::Point([x, y, z]) => write!(f, "({}, {}, {})", Number(*x), Number(*y), Number(*z)),
            Self::Color(rgb) => write!(f, "\"#{rgb:06X}\""),
            Self::Code(source) => f.write_str(source),
        }
    }
}

impl<'a> From<&'a str> for Value<'a> {
    fn from(source: &'a str) -> Self {
        let source = source.trim();
        let whole = source.trim_start_matches('-').bytes().all(|byte| byte.is_ascii_digit());
        number(source)
            .map(if whole { Self::Whole } else { Self::Number })
            .or_else(|| color(source).map(Self::Color))
            .or_else(|| point(source).map(Self::Point))
            .unwrap_or(Self::Code(source))
    }
}

impl Value<'_> {
    /// The number it is, if it is one.
    pub const fn number(self) -> Option<f32> {
        match self {
            Self::Number(number) | Self::Whole(number) => Some(number),
            _ => None,
        }
    }

    /// The value `t` of the way to `other`; what cannot blend holds.
    #[must_use]
    pub fn mix(self, other: Self, t: f32) -> Self {
        let blend = |a: f32, b: f32| a + (b - a) * t;
        match (self, other) {
            (Self::Number(a), Self::Number(b)) => Self::Number(blend(a, b)),
            (Self::Whole(a), Self::Whole(b)) => Self::Whole(blend(a, b).round()),
            (Self::Point(a), Self::Point(b)) => {
                Self::Point([blend(a[0], b[0]), blend(a[1], b[1]), blend(a[2], b[2])])
            }
            (Self::Color(a), Self::Color(b)) => {
                Self::Color([16, 8, 0].iter().fold(0, |rgb, shift| {
                    let channel = |color: u32| ((color >> shift) & 0xFF) as f32;
                    rgb | (blend(channel(a), channel(b)).clamp(0., 255.) as u32) << shift
                }))
            }
            _ => self,
        }
    }
}

fn number(source: &str) -> Option<f32> {
    source.parse().ok().or_else(|| constant(source)?.parse().ok())
}

fn color(source: &str) -> Option<u32> {
    if source.starts_with("m.") {
        return COLORS.iter().find(|swatch| swatch.source == source).map(|swatch| swatch.rgb);
    }
    let hex = source.trim_matches(['"', '\'']).strip_prefix('#')?;
    (hex.len() == 6).then(|| u32::from_str_radix(hex, 16).ok())?
}

/// Two or three numbers between brackets, or the name of a direction.
fn point(source: &str) -> Option<[f32; 3]> {
    let source = constant(source).unwrap_or(source).trim_start_matches("array");
    let inner = source.trim_matches(['(', ')', '[', ']']);
    if inner.len() == source.len() {
        return None;
    }
    let mut out = [0.; 3];
    let mut count = 0;
    for part in inner.trim_end_matches(',').split(',') {
        *out.get_mut(count)? = number(part.trim())?;
        count += 1;
    }
    (count > 1).then_some(out)
}

/// What a constant of ManimGX is, as Python shows it.
fn constant(source: &str) -> Option<&'static str> {
    let entry = source.starts_with("m.").then(|| find(source))??;
    (entry.role == Role::Constant).then_some(entry.doc)
}
