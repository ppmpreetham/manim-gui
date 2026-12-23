//! Pieces of source that edits are made of: samples, calls, flags and names.

use crate::catalog::{Entry, Role};
use std::fmt::{Display, Formatter, Result};

/// A sample with the layer it lands on in the place of each `$`.
pub struct Onto<'a>(pub &'a str, pub &'a str);

impl Display for Onto<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        let mut parts = self.0.split('$');
        f.write_str(parts.next().unwrap_or(""))?;
        parts.try_for_each(|part| {
            write!(f, "{}{part}", if self.1.is_empty() { "m.Dot()" } else { self.1 })
        })
    }
}

/// A flag of a record's head; nothing where it has no value.
pub struct FlagText<'a>(pub &'a str, pub Option<&'a str>);

impl Display for FlagText<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        self.1.map_or(Ok(()), |value| write!(f, ", {}={value}", self.0))
    }
}

/// An entry as a value: its name, or a call with what it needs, on a layer if it is a method.
pub struct Call<'a>(pub &'a Entry, pub &'a str);

impl Display for Call<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        let Self(entry, layer) = self;
        let owner = match entry.role {
            Role::Method | Role::Query if entry.owner != "Camera" => layer,
            _ => "m",
        };
        write!(f, "{owner}.{}", entry.name)?;
        if matches!(entry.role, Role::Constant | Role::Value | Role::Scene) {
            return Ok(());
        }
        let positional = entry.positional();
        let params = entry.params.iter().enumerate();
        let needed = params.filter(|(_, param)| !param.sample.is_empty());
        f.write_str("(")?;
        needed.enumerate().try_for_each(|(place, (own, param))| {
            let comma = if place > 0 { ", " } else { "" };
            let (name, equals) = if own < positional { ("", "") } else { (param.name, "=") };
            write!(f, "{comma}{name}{equals}{}", Onto(param.sample, layer))
        })?;
        f.write_str(")")
    }
}

/// Appends `source` with the whole word `old` as `new`.
pub fn rename(out: &mut String, source: &str, old: &str, new: &str) {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let mut from = 0;
    for (at, _) in source.match_indices(old) {
        let (before, after) = (&source[..at], &source[at + old.len()..]);
        let whole = !before.ends_with(word) && !before.ends_with('.') && !after.starts_with(word);
        if whole && !(after.starts_with('=') && !after.starts_with("==")) {
            out.push_str(&source[from..at]);
            out.push_str(new);
            from = at + old.len();
        }
    }
    out.push_str(&source[from..]);
}
