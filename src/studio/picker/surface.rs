//! What a color is picked on: a wheel, a ring around a square, or the chart of the CIE. Each is
//! drawn once, when it is first shown.

use super::Part;
use crate::color::{Hsv, Rgb, locus, xy_of, xy_to_rgb};
use gpui_kit::{Bounds, DevicePixels, Pixels, Point, Size, point, px, size};
use std::f32::consts::SQRT_2;

/// How wide and high a surface is.
pub const SIDE: f32 = 256.;
/// How many pixels it is drawn with, enough for a screen of twice the usual sharpness.
const PIXELS: u32 = 512;
/// The part of the ring's radius that is inside it.
const INNER: f32 = 0.74;
/// The knobs of the sliders.
pub const KNOB: f32 = 16.;

const CENTER: f32 = SIDE / 2.;
const RADIUS: f32 = CENTER - 0.5;
/// The square in the ring.
pub const SQUARE: f32 = RADIUS * INNER * SQRT_2 * 0.94;
pub const CORNER: f32 = CENTER - SQUARE / 2.;

/// How the chart, which is 0.8 wide and 0.9 high, is put in a square: its scale, and its left.
const fn chart(side: f32) -> (f32, f32) {
    let scale = side / 0.9;
    (scale, (side - 0.8 * scale) / 2.)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    Wheel,
    Ring,
    Chart,
}

impl Surface {
    pub const ALL: [Self; 3] = [Self::Wheel, Self::Ring, Self::Chart];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Wheel => "Wheel",
            Self::Ring => "Ring",
            Self::Chart => "CIE xy",
        }
    }

    /// What of a color is picked where the pointer was pressed.
    pub fn part(self, x: f32, y: f32) -> Part {
        let (x, y) = (x - CENTER, y - CENTER);
        let in_square = x.abs().max(y.abs()) <= SQUARE / 2. + 4.;
        match self {
            Self::Wheel => Part::Wheel,
            Self::Chart => Part::Chart,
            Self::Ring if in_square || x.hypot(y) < RADIUS * INNER * 0.95 => Part::Square,
            Self::Ring => Part::Ring,
        }
    }

    /// Where the knob of a color is; on the ring, that of its hue.
    pub fn knob(self, color: Hsv) -> (f32, f32) {
        let (sin, cos) = color.hue.to_radians().sin_cos();
        match self {
            Self::Wheel => {
                let out = color.saturation * RADIUS;
                (CENTER + out * cos, CENTER - out * sin)
            }
            Self::Ring => {
                let out = RADIUS * f32::midpoint(1., INNER);
                (CENTER - out * sin, CENTER - out * cos)
            }
            Self::Chart => place(xy_of(color), SIDE),
        }
    }

    /// The surface as pixels: blue, green, red and what covers, by which the others are dimmed.
    pub fn draw(self) -> (Size<DevicePixels>, Vec<u8>) {
        let mut pixels = vec![0; (PIXELS * PIXELS * 4) as usize];
        let side = PIXELS as f32;
        let rows = pixels.as_chunks_mut::<{ PIXELS as usize * 4 }>().0;
        for (y, row) in (0_u16..).map(|y| f32::from(y) + 0.5).zip(rows) {
            let (from, to) = if self == Self::Chart { across(y) } else { (0., side) };
            for (x, pixel) in (0_u16..).map(|x| f32::from(x) + 0.5).zip(row.as_chunks_mut::<4>().0)
            {
                if x < from || x > to {
                    continue;
                }
                let (color, covers) = if self == Self::Chart {
                    let (scale, left) = chart(side);
                    (xy_to_rgb((x - left) / scale, (side - y) / scale), 1.)
                } else {
                    self.round(x - side / 2., y - side / 2.)
                };
                let [r, g, b] = color.map(|side| (side * covers * 255.).round() as u8);
                *pixel = [b, g, r, (covers * 255.).round() as u8];
            }
        }
        (size(DevicePixels(PIXELS as i32), DevicePixels(PIXELS as i32)), pixels)
    }

    /// The color of the wheel or the ring at a place from its center, and how much it covers.
    fn round(self, x: f32, y: f32) -> (Rgb, f32) {
        let (edge, out) = (PIXELS as f32 / 2. - 1., x.hypot(y));
        let within = (edge + 0.5 - out).clamp(0., 1.);
        let color = |hue: f32, saturation| Hsv { hue, saturation, value: 1. }.rgb();
        if self == Self::Wheel {
            return (color(f32::atan2(-y, x).to_degrees(), (out / edge).min(1.)), within);
        }
        let beyond = (out - edge * INNER + 0.5).clamp(0., 1.);
        (color(f32::atan2(-x, -y).to_degrees(), 1.), within * beyond)
    }
}

/// From where to where a row of the chart can be seen.
fn across(y: f32) -> (f32, f32) {
    let side = PIXELS as f32;
    let mut from = place(locus().last().unwrap_or_default(), side);
    locus().map(|at| place(at, side)).fold((side, 0.), |(left, right), to| {
        let start = from;
        from = to;
        if (start.1 <= y) == (to.1 <= y) {
            return (left, right);
        }
        let x = start.0 + (y - start.1) / (to.1 - start.1) * (to.0 - start.0);
        (left.min(x), right.max(x))
    })
}

fn place((x, y): (f32, f32), side: f32) -> (f32, f32) {
    let (scale, left) = chart(side);
    (left + x * scale, side - y * scale)
}

/// Where a color of the chart is, on a surface that is somewhere in the window.
pub fn on_chart(at: Bounds<Pixels>, xy: (f32, f32)) -> Point<Pixels> {
    let (x, y) = place(xy, SIDE);
    at.origin + point(px(x), px(y))
}

impl Part {
    /// A color with this part of it picked at a place on the surface.
    pub fn pick(self, color: Hsv, x: f32, y: f32) -> Hsv {
        let (from_x, from_y) = (x - CENTER, y - CENTER);
        let turn = |angle: f32| angle.to_degrees().rem_euclid(360.);
        match self {
            Self::Wheel => Hsv {
                hue: turn(f32::atan2(-from_y, from_x)),
                saturation: (from_x.hypot(from_y) / RADIUS).min(1.),
                ..color
            },
            Self::Ring => Hsv { hue: turn(f32::atan2(-from_x, -from_y)), ..color },
            Self::Square => Hsv {
                saturation: ((x - CORNER) / SQUARE).clamp(0., 1.),
                value: 1. - ((y - CORNER) / SQUARE).clamp(0., 1.),
                ..color
            },
            Self::Chart => {
                let (scale, left) = chart(SIDE);
                let x = ((x - left) / scale).clamp(0., 0.8);
                let y = ((SIDE - y) / scale).clamp(0.001, 0.9);
                // black would stay black wherever it is put
                let value = if color.value < 0.02 { 1. } else { color.value };
                Hsv { value, ..Hsv::from_rgb(xy_to_rgb(x, y), color.hue) }
            }
            // the slider goes from the brightest to black
            Self::Value => {
                Hsv { value: 1. - ((x - KNOB / 2.) / (SIDE - KNOB)).clamp(0., 1.), ..color }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Hsv, Surface};

    #[test]
    fn a_color_is_picked_where_its_knob_is() {
        for surface in Surface::ALL {
            for code in [0xFF_2E8C, 0x33_AA55, 0x20_40FF, 0xF0_E010] {
                let color = Hsv::from_code(code, 0.);
                let (x, y) = surface.knob(color);
                let picked = surface.part(x, y).pick(Hsv { hue: 0., ..color }, x, y);
                assert!((picked.hue - color.hue).abs() < 0.5, "{surface:?} {code:06X}: {picked:?}");
                assert!((picked.saturation - color.saturation).abs() < 0.01, "{surface:?}");
            }
        }
    }

    #[test]
    fn a_surface_is_drawn_inside_its_edge() {
        for surface in Surface::ALL {
            let (size, pixels) = surface.draw();
            let covers = |x: i32, y: i32| pixels[((y * size.width.0 + x) * 4 + 3) as usize];
            assert_eq!(covers(0, 0), 0, "{surface:?}");
            let middle = size.width.0 / 2;
            assert_eq!(covers(middle, middle) > 0, surface != Surface::Ring, "{surface:?}");
            assert_eq!(covers(middle, 30) > 0, surface != Surface::Chart, "{surface:?}");
        }
    }
}
