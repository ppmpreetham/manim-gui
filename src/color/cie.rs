//! The colors an eye can see, by where the CIE put them in 1931.

use super::{Hsv, Matrix, Rgb, encoded, linear, times};
use std::iter::once;

/// White, and the red, green and blue of a screen.
pub const D65: (f32, f32) = (0.3127, 0.3290);
pub const PRIMARIES: [(f32, f32); 3] = [(0.64, 0.33), (0.30, 0.60), (0.15, 0.06)];

/// The pure colors, from 380 nm on in steps of 10.
const LOCUS: [(f32, f32); 33] = [
    (0.1741, 0.0050),
    (0.1738, 0.0049),
    (0.1733, 0.0048),
    (0.1726, 0.0048),
    (0.1714, 0.0051),
    (0.1689, 0.0069),
    (0.1644, 0.0109),
    (0.1566, 0.0177),
    (0.1440, 0.0297),
    (0.1241, 0.0578),
    (0.0913, 0.1327),
    (0.0454, 0.2950),
    (0.0082, 0.5384),
    (0.0139, 0.7502),
    (0.0743, 0.8338),
    (0.1547, 0.8059),
    (0.2296, 0.7543),
    (0.3016, 0.6923),
    (0.3731, 0.6245),
    (0.4441, 0.5547),
    (0.5125, 0.4866),
    (0.5752, 0.4242),
    (0.6270, 0.3725),
    (0.6658, 0.3340),
    (0.6915, 0.3083),
    (0.7079, 0.2920),
    (0.7190, 0.2809),
    (0.7260, 0.2740),
    (0.7300, 0.2700),
    (0.7320, 0.2680),
    (0.7334, 0.2666),
    (0.7344, 0.2656),
    (0.7347, 0.2653),
];

/// The edge of what can be seen, as a smooth line.
pub fn locus() -> impl Iterator<Item = (f32, f32)> {
    const STEPS: usize = 6;
    let last = LOCUS.len() - 1;
    let between = move |nth: usize| {
        let near = [nth.saturating_sub(1), nth, nth + 1, (nth + 2).min(last)].map(|at| LOCUS[at]);
        (0..STEPS).map(move |step| {
            let t = step as f32 / STEPS as f32;
            let blend = |[a, b, c, d]: [f32; 4]| {
                let bend = (2. * a - 5. * b + 4. * c - d) + (3. * b - a - 3. * c + d) * t;
                0.5 * (2. * b + (c - a + bend * t) * t)
            };
            (blend(near.map(|(x, _)| x)), blend(near.map(|(_, y)| y)))
        })
    };
    (0..last).flat_map(between).chain(once(LOCUS[last]))
}

/// The brightest a screen shows of a color.
pub fn xy_to_rgb(x: f32, y: f32) -> Rgb {
    const RGB: Matrix = [
        [3.240_454_2, -1.537_138_5, -0.498_531_4],
        [-0.969_266, 1.876_010_8, 0.041_556],
        [0.055_643_4, -0.204_025_9, 1.057_225_2],
    ];
    let y = y.max(1e-4);
    let light = times(&RGB, [x / y, 1., (1. - x - y) / y]).map(|side| side.max(0.));
    let most = light.into_iter().fold(1e-6, f32::max);
    light.map(|side| encoded(side / most))
}

/// Where a color is, however bright.
pub fn xy_of(color: Hsv) -> (f32, f32) {
    const XYZ: Matrix = [
        [0.412_456_4, 0.357_576_1, 0.180_437_5],
        [0.212_672_9, 0.715_152_2, 0.072_175],
        [0.019_333_9, 0.119_192, 0.950_304_1],
    ];
    let [x, y, z] = times(&XYZ, color.bright().rgb().map(linear));
    (x / (x + y + z), y / (x + y + z))
}

#[cfg(test)]
mod tests {
    use super::{D65, Hsv, PRIMARIES, xy_of, xy_to_rgb};

    #[test]
    fn white_and_the_primaries_are_where_they_belong() {
        let colors = [0xFF_FFFF, 0xFF_0000, 0x00_FF00, 0x00_00FF];
        for (code, (x, y)) in colors.into_iter().zip([D65].into_iter().chain(PRIMARIES)) {
            let at = xy_of(Hsv::from_code(code, 0.));
            assert!((at.0 - x).abs() < 1e-3 && (at.1 - y).abs() < 1e-3, "{code:06X}: {at:?}");
            assert_eq!(Hsv::from_rgb(xy_to_rgb(at.0, at.1), 0.).code(), code);
        }
    }
}
