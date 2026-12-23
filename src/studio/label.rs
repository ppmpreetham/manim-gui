//! Text for the screen, spelled on the stack: gpui keeps a short one without a heap allocation.

use gpui_kit::SharedString;
use std::{
    fmt::{Display, Formatter, Result, Write as _},
    io::Write as _,
    str::from_utf8,
};

/// The longest text that is spelled without the heap.
const ROOM: usize = 128;

/// A value as gpui shows it.
pub fn label(value: impl Display) -> SharedString {
    let mut buffer = [0; ROOM];
    let mut room = &mut buffer[..];
    let written = write!(room, "{value}").is_ok();
    let used = ROOM - room.len();
    match from_utf8(&buffer[..used]) {
        Ok(text) if written => SharedString::new(text),
        _ => value.to_string().into(),
    }
}

/// A Python name as words, the first with a capital.
pub struct Words<'a>(pub &'a str);

impl Display for Words<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        self.0.char_indices().try_for_each(|(at, letter)| match letter {
            '_' => f.write_char(' '),
            _ if at == 0 => write!(f, "{}", letter.to_uppercase()),
            _ => f.write_char(letter),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{ROOM, Words, label};

    #[test]
    fn a_label_says_the_whole_text_however_long() {
        let long = "é".repeat(ROOM);
        assert_eq!(label(&long).as_ref(), long);
        assert_eq!(label(Words("fill_opacity")).as_ref(), "Fill opacity");
    }
}
