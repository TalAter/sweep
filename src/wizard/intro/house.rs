//! The ice behind the script: a huge dim house that shrinks onto the card while a stone
//! slides to its button, ending as the picture in `art`.
use super::art::Picture;
use super::broom::{LAND, LEAVE, STROKES};
use super::math::{Point, lerp, noise, smooth, steps};
use super::raster::{Canvas, Rgb, hex, mix, scale};
use super::{Place, SHINE, Tones};

/// When the house shrinks into the card, and when the stone slides in to rest at `SHINE`.
const SHRINK: (f32, f32) = (3.95, 5.00);
pub(super) const SETTLED: f32 = SHRINK.1;
const STONE_IN: f32 = 4.00;
const STONE_RADIUS: f32 = 0.31;
/// Where the picture has the stone and the middle of its rings, in house radii from the
/// picture's own middle, and how far out its ice reaches.
const REST: Point = [-0.01, 0.0];
const MIDDLE: Point = [0.0, 0.028];
const EDGE: f32 = 0.975;
/// How far out the picture's white and red rings reach.
const WHITE: f32 = 0.719;
const RED: f32 = 0.488;
/// The shadow the picture's stone casts: its middle from the stone's, the distances at
/// which it is full and gone, and its color.
const CAST_FROM: Point = [0.04, 0.11];
const CAST: (f32, f32) = (0.232, 0.494);
const CAST_COLOR: u32 = 0x01081a;
/// After the stone stops, the picture's own stone and shadow replace the moving ones.
const SET: f32 = 0.3;

struct House<'a> {
    picture: &'a Picture,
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
    picture: &Picture,
    tones: &Tones,
) {
    let (width, height) = (canvas.width as f32, canvas.height as f32);
    let k = ((t - SHRINK.0) / (SHRINK.1 - SHRINK.0)).clamp(0.0, 1.0);
    let settled = k * k * k * (k * (k * 6.0 - 15.0) + 10.0);
    let target = [place.x * 2.0, place.y * 4.0];
    let grow = |from: f32, to: f32| lerp(from.ln(), to.ln(), settled).exp();
    // A house with no place to rest shrinks away once the stone has stopped.
    let gone = if place.rests {
        0.0
    } else {
        smooth(SHINE, super::END, t)
    };
    let radius = place.radius * 4.0 * (1.0 - gone);
    if radius < 0.5 {
        return;
    }
    let house = House {
        picture,
        center: std::array::from_fn(|i| lerp(stage[i], target[i], settled)),
        radius: grow((height * 0.80).max(98.0), radius),
        settled,
    };
    // Ice beyond the house closes in on it like an iris.
    let iris = grow(width.hypot(height), radius * EDGE);
    let stone = stone_at(t, picture.rise);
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
            let granite = granite(picture, [p[0] - stone[0], p[1] - stone[1]], t);
            let sample = granite.or_else(|| house.ice(p, t, stone, iris, tones));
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
}

impl House<'_> {
    /// The ice at `p`, in house radii: thin dim rings out to `iris` while large, the picture
    /// once settled.
    fn ice(&self, p: Point, t: f32, stone: Point, iris: f32, tones: &Tones) -> Option<Rgb> {
        let rise = self.picture.rise;
        let r = (p[0] - MIDDLE[0]).hypot(p[1] - MIDDLE[1] + rise);
        let soft = lerp(0.8, 0.2, self.settled) / self.radius;
        let within = |large: f32, small: f32| {
            let edge = lerp(large, small, self.settled);
            smooth(edge + soft, edge - soft, r)
        };
        // Full color only arrives once the rings have mostly left the text.
        let bright = self.settled.powi(3);
        let calm = mix(tones.ice, tones.deep, steps(smooth(0.1, 0.95, r), 6.0));
        let pale = mix(calm, tones.white, bright);
        let band = |dim: Rgb, full: Rgb| mix(mix(calm, dim, 0.9), full, bright);
        let mut c = mix(calm, band(tones.dim_blue, tones.blue), within(1.0, EDGE));
        c = mix(c, pale, within(0.83, WHITE));
        c = mix(c, band(tones.dim_red, tones.red), within(0.62, RED));
        c = mix(c, pale, within(RED, 0.1));
        let set = smooth(SHINE, SHINE + SET, t);
        // A small drop shadow while the stone travels deepens into the picture's as it
        // nears its rest, so nothing changes once it stops.
        let from = |dx: f32, dy: f32| (p[0] - stone[0] - dx).hypot(p[1] - stone[1] - dy);
        let near = smooth(
            0.9,
            0.0,
            (stone[0] - REST[0]).hypot(stone[1] - REST[1] + rise),
        );
        let travelling = 0.85 * smooth(0.42, 0.24, from(0.12, 0.19));
        let resting = smooth(CAST.1, CAST.0, from(CAST_FROM[0], CAST_FROM[1]));
        let shade = mix(tones.shade, hex(CAST_COLOR), near);
        c = mix(c, shade, lerp(travelling, resting, near));
        // The picture arrives with the color, and last where the stone comes to rest.
        let reach = smooth(0.55, 0.75, r);
        let drawn = lerp(set, bright, reach);
        let picture = self.picture.at(p);
        if drawn >= 1.0 {
            return picture;
        }
        (r * self.radius < iris).then(|| picture.map_or(c, |picture| mix(c, picture, drawn)))
    }
}

/// The stone's position in house radii: in from the right, curling as it slows.
fn stone_at(t: f32, rise: f32) -> Point {
    let left = 1.0 - ((t - STONE_IN) / (SHINE - STONE_IN)).clamp(0.0, 1.0);
    [
        REST[0] + 3.4 * left.powf(1.7),
        REST[1] - rise + 0.8 * left.powf(1.2),
    ]
}

/// The picture's stone at `p` from its middle, turning until it stops.
fn granite(picture: &Picture, p: Point, t: f32) -> Option<Rgb> {
    if p[0].hypot(p[1]) > STONE_RADIUS {
        return None;
    }
    let left = 1.0 - ((t - STONE_IN) / (SHINE - STONE_IN)).clamp(0.0, 1.0);
    let (sin, cos) = (3.5 * left.powf(1.5)).sin_cos();
    picture.at([
        REST[0] + p[0] * cos + p[1] * sin,
        REST[1] - picture.rise + p[1] * cos - p[0] * sin,
    ])
}
