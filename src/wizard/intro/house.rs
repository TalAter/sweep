//! The ice behind the script: a huge dim house that shrinks onto the card while a stone
//! slides to its button.
use super::broom::{LAND, LEAVE, STROKES};
use super::math::{Point, lerp, noise, rounded_box, smooth, steps};
use super::raster::{Canvas, Rgb, mix, scale};
use super::{Place, SHINE, Tones};

/// When the house shrinks into the card, and when the stone slides in to rest at `SHINE`.
const SHRINK: (f32, f32) = (3.95, 5.00);
const STONE_IN: f32 = 4.00;
const STONE_RADIUS: f32 = 0.30;

struct House {
    center: Point,
    radius: f32,
    /// 0 while it fills the screen, 1 in its place on the card.
    settled: f32,
}

/// `stage` is the pixel the large house is centered on. `swept` holds when each pixel was
/// cleaned, or is `None` once the house has settled.
pub(super) fn draw(
    canvas: &mut Canvas,
    t: f32,
    swept: Option<&[f32]>,
    stage: Point,
    place: Place,
    tones: &Tones,
) {
    let (width, height) = (canvas.width as f32, canvas.height as f32);
    let k = ((t - SHRINK.0) / (SHRINK.1 - SHRINK.0)).clamp(0.0, 1.0);
    let settled = k * k * k * (k * (k * 6.0 - 15.0) + 10.0);
    let target = [place.x * 2.0, place.y * 4.0];
    let grow = |from: f32, to: f32| lerp(from.ln(), to.ln(), settled).exp();
    let radius = place.radius * 4.0;
    let house = House {
        center: std::array::from_fn(|i| lerp(stage[i], target[i], settled)),
        radius: grow((height * 0.80).max(98.0), radius),
        settled,
    };
    // Ice beyond the house closes in on it like an iris.
    let iris = grow(width.hypot(height), radius);
    let stone = stone_at(t);
    for (i, pixel) in canvas.pixels.iter_mut().enumerate() {
        let (x, y) = (i % canvas.width, i / canvas.width);
        let cleaned = swept.map_or(LEAVE, |swept| swept[i]);
        if cleaned > t {
            continue;
        }
        // Four samples; a pixel at least half covered is solid.
        let (mut color, mut hits) = ([0.0; 3], 0.0);
        for (ox, oy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
            let p = [
                (x as f32 + ox - house.center[0]) / house.radius,
                (y as f32 + oy - house.center[1]) / house.radius,
            ];
            let granite = granite([p[0] - stone[0], p[1] - stone[1]], t, tones);
            // At rest the ice has one color per cell: many fonts draw block glyphs shorter
            // than the line, which would leave seams in a shape this small.
            let p = if settled < 1.0 {
                p
            } else {
                [
                    ((x & !1) as f32 + 1.0 - house.center[0]) / house.radius,
                    ((y & !3) as f32 + 2.0 - house.center[1]) / house.radius,
                ]
            };
            let sample = granite.or_else(|| {
                (p[0].hypot(p[1]) * house.radius < iris).then(|| house.ice(p, stone, tones))
            });
            if let Some(sample) = sample {
                color = std::array::from_fn(|c| color[c] + sample[c]);
                hits += 1.0;
            }
        }
        if hits < 2.0 {
            continue;
        }
        let mut color = scale(color, 1.0 / hits);
        if let Some(swept) = swept {
            // Still warm where the broom just passed; one warmth per cell keeps it a flat
            // color, half the bytes of a two-tone glyph.
            let middle = swept[(y & !3 | 2) * canvas.width + (x & !1)];
            let cleaned = if middle <= t { middle } else { cleaned };
            let age = t - cleaned;
            let stroke = ((cleaned - LAND) / (LEAVE - LAND) * STROKES) as i32;
            let streak = 0.22 + 0.33 * noise(x as i32 / 4, stroke);
            let heat = (-age * 13.0).exp() * 0.55 + (-age * 2.6).exp() * streak;
            color = mix(color, tones.heat, steps(heat * (1.0 - settled), 14.0));
        }
        *pixel = (color, 1.0);
    }
    if t >= SHINE {
        canvas.flatten();
    }
}

impl House {
    /// The rings at `p`, in house radii: thin dim bands while large, the full target when
    /// settled.
    fn ice(&self, p: Point, stone: Point, tones: &Tones) -> Rgb {
        let r = p[0].hypot(p[1]);
        let soft = if self.settled < 1.0 { 0.8 } else { 0.1 } / self.radius;
        let within = |large: f32, small: f32| {
            let edge = lerp(large, small, self.settled);
            smooth(edge + soft, edge - soft, r)
        };
        // Full color only arrives once the rings have mostly left the text.
        let bright = self.settled.powi(3);
        let calm = mix(tones.ice, tones.deep, steps(smooth(0.1, 0.95, r), 6.0));
        let pale = mix(calm, tones.white, bright);
        let band = |dim: Rgb, full: Rgb| mix(mix(calm, dim, 0.9), full, bright);
        let mut c = mix(calm, band(tones.dim_blue, tones.blue), within(1.0, 1.0));
        c = mix(c, pale, within(0.83, 0.66));
        c = mix(c, band(tones.dim_red, tones.red), within(0.62, 0.43));
        c = mix(c, pale, within(0.51, 0.1));
        let gap = (p[0] - stone[0] - 0.03).hypot(p[1] - stone[1] - 0.05) - STONE_RADIUS;
        mix(c, tones.shade, 0.5 * smooth(0.12, -0.05, gap))
    }
}

/// The stone's position in house radii: in from the right, curling as it slows.
fn stone_at(t: f32) -> Point {
    let left = 1.0 - ((t - STONE_IN) / (SHINE - STONE_IN)).clamp(0.0, 1.0);
    [3.4 * left.powf(1.7), 0.8 * left.powf(1.2)]
}

/// The stone seen from above, at `p` from its middle.
fn granite(p: Point, t: f32, tones: &Tones) -> Option<Rgb> {
    let r = p[0].hypot(p[1]) / STONE_RADIUS;
    if r > 1.0 {
        return None;
    }
    let left = 1.0 - ((t - STONE_IN) / (SHINE - STONE_IN)).clamp(0.0, 1.0);
    let (sin, cos) = (-0.5 + 3.5 * left.powf(1.5)).sin_cos();
    let q = [
        (p[0] * cos + p[1] * sin) / STONE_RADIUS,
        (p[1] * cos - p[0] * sin) / STONE_RADIUS,
    ];
    if rounded_box(q, [0.58, 0.28], 0.28) < 0.0 {
        return Some(mix(tones.gold, [1.0; 3], smooth(0.1, -0.15, q[1]) * 0.35));
    }
    // Lit from the upper left, darker where the side curves away.
    let facing = -(p[0] + p[1]) / STONE_RADIUS * 0.7;
    let light = 0.72 + 0.30 * facing * r - 0.22 * smooth(0.7, 1.0, r);
    Some([light * 0.80, light * 0.87, light])
}
