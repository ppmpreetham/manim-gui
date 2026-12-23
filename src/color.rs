//! Colors: what a picker needs to turn, spell and read them. The maths is of the color picker in
//! zopra-components.

mod cie;
mod text;

pub use cie::{D65, PRIMARIES, locus, xy_of, xy_to_rgb};
pub use text::{Format, Spelled, read};

/// Red, green and blue as a screen has them, each from 0 to 1.
pub type Rgb = [f32; 3];

type Matrix = [[f32; 3]; 3];

/// A color as it is picked. It keeps its hue where red, green and blue have none, as in a gray.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hsv {
    pub hue: f32,
    pub saturation: f32,
    pub value: f32,
}

impl Hsv {
    pub const WHITE: Self = Self { hue: 0., saturation: 0., value: 1. };

    /// A color of red, green and blue; a gray takes the hue that is given.
    pub fn from_rgb(rgb: Rgb, hue: f32) -> Self {
        let [r, g, b] = rgb.map(|side| side.clamp(0., 1.));
        let value = r.max(g).max(b);
        let range = value - r.min(g).min(b);
        let hue = if range < 1e-6 {
            hue
        } else if value <= r {
            ((g - b) / range).rem_euclid(6.) * 60.
        } else if value <= g {
            ((b - r) / range + 2.) * 60.
        } else {
            ((r - g) / range + 4.) * 60.
        };
        Self { hue, saturation: if value > 0. { range / value } else { 0. }, value }
    }

    pub fn from_code(code: u32, hue: f32) -> Self {
        Self::from_rgb([16, 8, 0].map(|shift| ((code >> shift) & 0xFF) as f32 / 255.), hue)
    }

    pub fn rgb(self) -> Rgb {
        let sector = self.hue.rem_euclid(360.) / 60.;
        let most = self.value * self.saturation;
        let next = most * (1. - (sector % 2. - 1.).abs());
        let rgb = match sector as u32 {
            0 => [most, next, 0.],
            1 => [next, most, 0.],
            2 => [0., most, next],
            3 => [0., next, most],
            4 => [next, 0., most],
            _ => [most, 0., next],
        };
        rgb.map(|side| side + self.value - most)
    }

    /// The six digits of a color.
    pub fn code(self) -> u32 {
        self.rgb().iter().fold(0, |code, side| code << 8 | (side * 255.).round() as u32)
    }

    /// The same color, as bright as it gets.
    pub const fn bright(self) -> Self {
        Self { value: 1., ..self }
    }

    fn hsl(self) -> [f32; 3] {
        let light = self.value * (1. - self.saturation / 2.);
        let room = light.min(1. - light);
        [self.hue, if room > 0. { (self.value - light) / room } else { 0. }, light]
    }

    fn from_hsl([hue, saturation, light]: [f32; 3]) -> Self {
        let value = light + saturation * light.min(1. - light);
        Self { hue, saturation: if value > 0. { 2. * (1. - light / value) } else { 0. }, value }
    }

    fn oklch(self) -> [f32; 3] {
        let [light, a, b] = oklab(self.rgb().map(linear));
        let chroma = a.hypot(b);
        let hue = if chroma < 4e-4 { 0. } else { b.atan2(a).to_degrees().rem_euclid(360.) };
        [light, chroma, hue]
    }

    /// The color, and whether a screen had to be given the nearest one it can show.
    fn from_oklch([light, chroma, hue]: [f32; 3], gray: f32) -> (Self, bool) {
        let (sin, cos) = hue.to_radians().sin_cos();
        let at = |chroma: f32| from_oklab([light, chroma * cos, chroma * sin]);
        let fits = |rgb: Rgb| rgb.iter().all(|side| (-1e-4..=1.0001).contains(side));
        let clipped = !fits(at(chroma));
        let (mut most, mut over) = if clipped { (0., chroma) } else { (chroma, chroma) };
        for _ in 0..24 {
            let middle = f32::midpoint(most, over);
            *if fits(at(middle)) { &mut most } else { &mut over } = middle;
        }
        (Self::from_rgb(at(most).map(|side| encoded(side.clamp(0., 1.))), gray), clipped)
    }
}

/// A side of a color as light, and back as a screen has it.
fn linear(side: f32) -> f32 {
    if side <= 0.040_45 { side / 12.92 } else { ((side + 0.055) / 1.055).powf(2.4) }
}

fn encoded(side: f32) -> f32 {
    if side <= 0.003_130_8 { side * 12.92 } else { 1.055 * side.powf(1. / 2.4) - 0.055 }
}

fn times(matrix: &Matrix, by: [f32; 3]) -> [f32; 3] {
    matrix.each_ref().map(|row| row.iter().zip(by).map(|(a, b)| a * b).sum())
}

fn oklab(rgb: Rgb) -> [f32; 3] {
    const CONES: Matrix = [
        [0.412_221_47, 0.536_332_54, 0.051_445_99],
        [0.211_903_5, 0.680_699_5, 0.107_396_96],
        [0.088_302_46, 0.281_718_84, 0.629_978_7],
    ];
    const LAB: Matrix = [
        [0.210_454_26, 0.793_617_8, -0.004_072_047],
        [1.977_998_5, -2.428_592_2, 0.450_593_7],
        [0.025_904_037, 0.782_771_77, -0.808_675_77],
    ];
    times(&LAB, times(&CONES, rgb).map(f32::cbrt))
}

fn from_oklab(lab: [f32; 3]) -> Rgb {
    const CONES: Matrix = [
        [1., 0.396_337_78, 0.215_803_76],
        [1., -0.105_561_346, -0.063_854_17],
        [1., -0.089_484_18, -1.291_485_5],
    ];
    const RGB: Matrix = [
        [4.076_741_7, -3.307_711_6, 0.230_969_93],
        [-1.268_438, 2.609_757_4, -0.341_319_4],
        [-0.004_196_086, -0.703_418_6, 1.707_614_7],
    ];
    times(&RGB, times(&CONES, lab).map(|cone| cone * cone * cone))
}

#[cfg(test)]
mod tests {
    use super::Hsv;

    #[test]
    fn a_color_survives_being_picked() {
        for code in (0..=0xFF_FFFF).step_by(4099) {
            let color = Hsv::from_code(code, 0.);
            assert_eq!(color.code(), code, "{code:06X}");
            assert_eq!(Hsv::from_hsl(color.hsl()).code(), code, "{code:06X} by hsl");
            let (back, _) = Hsv::from_oklch(color.oklch(), 0.);
            assert_eq!(back.code(), code, "{code:06X} by oklch");
        }
    }

    #[test]
    fn a_gray_keeps_the_hue_it_is_given() {
        assert!((Hsv::from_code(0x80_8080, 200.).hue - 200.).abs() < f32::EPSILON);
    }
}
