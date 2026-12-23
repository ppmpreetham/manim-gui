//! Writing a record. The type says which part comes next, so a record cannot be left unfinished:
//! a head must be written before its items, and only a closed record gives the source back.

use super::{
    record::{CLOSE, INDENT},
    value::Number,
};
use std::{
    fmt::{Arguments, Display, Write},
    marker::PhantomData,
};

/// The state of a draft whose record has yet to begin.
pub enum Head {}
/// The state of a draft that takes the record's items.
pub enum Body {}

/// A record being written at the end of `out`.
#[must_use = "a draft is unfinished source until it is closed"]
pub struct Draft<'b, State> {
    out: &'b mut String,
    state: PhantomData<State>,
}

impl<'b> Draft<'b, Head> {
    pub fn new(out: &'b mut String) -> Self {
        Self { out, state: PhantomData }
    }

    /// `name = self.verb(head)(`, the name left out if it is empty.
    pub fn head(self, name: &str, verb: &str, head: impl Display) -> Draft<'b, Body> {
        let equals = if name.is_empty() { "" } else { " = " };
        put(self.out, format_args!("{INDENT}{name}{equals}self.{verb}({head})("));
        Draft { out: self.out, state: PhantomData }
    }
}

impl Draft<'_, Body> {
    /// Writes one item by itself, for a record that is there already.
    pub fn item_into(out: &mut String, value: impl Display) {
        line(out, value);
    }
}

impl<'b> Draft<'b, Body> {
    pub fn item(self, value: impl Display) -> Self {
        line(self.out, value);
        self
    }

    pub fn keyword(self, name: &str, value: impl Display) -> Self {
        self.item(format_args!("{name}={value}"))
    }

    pub fn key(self, time: f32, value: impl Display, ease: &str) -> Self {
        self.item(format_args!("({}, {value}, {ease})", Number(time)))
    }

    /// Ends the record.
    pub fn close(self) {
        self.out.push_str(CLOSE);
    }
}

fn line(out: &mut String, value: impl Display) {
    put(out, format_args!("\n{INDENT}    {value},"));
}

/// Appends to a string, which cannot fail.
pub(super) fn put(out: &mut String, text: Arguments<'_>) {
    out.write_fmt(text).unwrap_or_default();
}
