//! Colors as they are written: `#ff2e8c`, `rgb(255 46 140)`, `hsl(333deg 100% 59%)` and
//! `oklch(0.66 0.24 3.8)`.

use super::Hsv;
use std::fmt::{Display, Formatter, Result};

/// A way to write a color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Hex,
    Rgb,
    Hsl,
    Oklch,
}

impl Format {
    pub const ALL: [Self; 4] = [Self::Hex, Self::Rgb, Self::Hsl, Self::Oklch];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Hex => "HEX",
            Self::Rgb => "RGB",
            Self::Hsl => "HSL",
            Self::Oklch => "OKLCH",
        }
    }
}

/// A color, written.
pub struct Spelled(pub Hsv, pub Format);

impl Display for Spelled {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        let Self(color, format) = self;
        match format {
            Format::Hex => write!(f, "#{:06x}", color.code()),
            Format::Rgb => {
                let [r, g, b] = color.rgb().map(|side| (side * 255.).round());
                write!(f, "rgb({r} {g} {b})")
            }
            Format::Hsl => {
                let [hue, saturation, light] = color.hsl();
                let part = |part: f32| (part * 100.).round();
                write!(f, "hsl({}deg {}% {}%)", hue.round(), part(saturation), part(light))
            }
            Format::Oklch => {
                let [light, chroma, hue] = color.oklch();
                let near = |number: f32, to: f32| (number * to).round() / to;
                write!(f, "oklch({} {} {})", near(light, 1e3), near(chroma, 1e3), near(hue, 10.))
            }
        }
    }
}

/// The color a text says, and whether it is only the nearest a screen can show. A gray takes the
/// hue that is given.
pub fn read(text: &str, hue: f32) -> Option<(Hsv, bool)> {
    let text = text.trim();
    let Some((name, rest)) = text.split_once('(') else {
        return Some((Hsv::from_code(hex(text)?, hue), false));
    };
    let apart = |letter: char| letter.is_whitespace() || letter == ',';
    let mut parts = rest.strip_suffix(')')?.split(apart).filter(|part| !part.is_empty());
    let [a, b, c] = [parts.next()?, parts.next()?, parts.next()?];
    if parts.next().is_some() {
        return None;
    }
    let is = |other: &str| name.trim().eq_ignore_ascii_case(other);
    let share = |part| number(part, 100.).map(|part| (part / 100.).clamp(0., 1.));
    if is("rgb") {
        let side = |part| number(part, 255.).map(|side| side / 255.);
        Some((Hsv::from_rgb([side(a)?, side(b)?, side(c)?], hue), false))
    } else if is("hsl") {
        Some((Hsv::from_hsl([angle(a)?, share(b)?, share(c)?]), false))
    } else if is("oklch") {
        let light = number(a, 1.)?.clamp(0., 1.);
        Some(Hsv::from_oklch([light, number(b, 0.4)?.max(0.), angle(c)?], hue))
    } else {
        None
    }
}

/// The six digits of a color, each of three counting twice.
fn hex(text: &str) -> Option<u32> {
    let digits = text.strip_prefix('#').unwrap_or(text);
    let code = u32::from_str_radix(digits, 16).ok().filter(|_| !digits.starts_with('+'))?;
    match digits.len() {
        3 => {
            Some([8, 4, 0].iter().fold(0, |all, shift| (all << 8) | (((code >> shift) & 0xF) * 17)))
        }
        6 => Some(code),
        _ => None,
    }
}

/// A number, or as many hundredths of a whole.
fn number(text: &str, whole: f32) -> Option<f32> {
    let share = text.strip_suffix('%');
    let number: f32 = share.unwrap_or(text).parse().ok()?;
    let number = if share.is_some() { number / 100. * whole } else { number };
    number.is_finite().then_some(number)
}

fn angle(text: &str) -> Option<f32> {
    Some(number(text.strip_suffix("deg").unwrap_or(text), 360.)?.rem_euclid(360.))
}

#[cfg(test)]
mod tests {
    use super::{Format, Spelled, read};

    #[test]
    fn a_color_is_read_however_it_is_written() {
        for text in
            ["#ff2e8c", "FF2E8C", "rgb(255 46 140)", "RGB(255, 46, 140)", "rgb(100% 46 140)"]
        {
            assert_eq!(read(text, 0.).map(|(color, _)| color.code()), Some(0xFF_2E8C), "{text}");
        }
        assert_eq!(read("#f08", 0.).map(|(color, _)| color.code()), Some(0xFF_0088));
    }

    #[test]
    fn a_color_is_written_every_way() {
        let written = ["#ff0000", "rgb(255 0 0)", "hsl(0deg 100% 50%)", "oklch(0.628 0.258 29.2)"];
        let (red, _) = read("#ff0000", 0.).expect("red");
        for (format, text) in Format::ALL.into_iter().zip(written) {
            assert_eq!(Spelled(red, format).to_string(), text);
            // written with three places, it may be read a step beside
            let code = read(text, 0.).map(|(color, _)| color.code());
            assert!(code.is_some_and(|code| code >> 16 == 0xFF && code & 0xFFFF < 2), "{text}");
        }
    }

    #[test]
    fn a_color_no_screen_has_is_told_apart() {
        assert!(read("oklch(0.7 0.4 150)", 0.).is_some_and(|(_, clipped)| clipped));
        assert!(read("oklch(0.628 0.25 29.2)", 0.).is_some_and(|(_, clipped)| !clipped));
    }

    #[test]
    fn what_is_no_color_is_not_read() {
        for text in ["", "#12", "+12345", "rgb(1 2)", "hsl(a b c)", "banana", "rgb(1 2 3", "é("] {
            assert!(read(text, 0.).is_none(), "{text}");
        }
    }
}
