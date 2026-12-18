//! Turns a small RGBA image into terminal cells, 2×4 pixels each.
use ratatui::style::Color;

/// Linear 0–1 channels; values outside the range clamp when drawn.
pub(super) type Rgb = [f32; 3];

pub(super) fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}
pub(super) fn scale(a: Rgb, k: f32) -> Rgb {
    a.map(|v| v * k)
}
pub(super) fn hex(v: u32) -> Rgb {
    [v >> 16, v >> 8, v].map(|c| (c & 255) as f32 / 255.0)
}
pub(super) fn color(c: Rgb) -> Color {
    let [r, g, b] = c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    Color::Rgb(r, g, b)
}
fn distance(a: Rgb, b: Rgb) -> f32 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum()
}
fn luminance(c: Rgb) -> f32 {
    0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]
}
fn mean(colors: impl Iterator<Item = Rgb>) -> Rgb {
    let (mut sum, mut n) = ([0.0; 3], 0.0);
    for c in colors {
        sum = std::array::from_fn(|i| sum[i] + c[i]);
        n += 1.0;
    }
    sum.map(|v| v / f32::max(n, 1.0))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Glyph {
    pub ch: char,
    pub fg: Color,
    pub bg: Color,
    /// Swaps the colors when drawn, which is the only way to paint the terminal's own
    /// background over a filled cell.
    pub reversed: bool,
}

/// Pixels carry a color and a coverage: 1 is solid, 0 leaves the terminal's own
/// background, and anything between is dithered into dots.
pub(super) struct Canvas {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<(Rgb, f32)>,
    /// Set for a picture that stays on screen: cells are fitted to hide the seams that
    /// short block glyphs leave, which motion hides by itself.
    pub still: bool,
    /// Set where block characters leave gaps: every cell is one color or left alone.
    pub whole: bool,
}

impl Canvas {
    pub fn new(cols: u16, rows: u16) -> Self {
        let (width, height) = (cols as usize * 2, rows as usize * 4);
        Self {
            width,
            height,
            pixels: vec![([0.0; 3], 0.0); width * height],
            still: false,
            whole: false,
        }
    }
    /// Paints over part of a pixel; on bare background it leaves a dot or nothing.
    pub fn blend(&mut self, x: f32, y: f32, c: Rgb, strength: f32) {
        if x < 0.0 || y < 0.0 || x as usize >= self.width || y as usize >= self.height {
            return;
        }
        let pixel = &mut self.pixels[y as usize * self.width + x as usize];
        *pixel = if pixel.1 >= 1.0 {
            (mix(pixel.0, c, strength), 1.0)
        } else {
            (c, strength)
        };
    }
    /// The color behind text in a cell, if the canvas covers most of it.
    pub fn backdrop(&self, col: usize, row: usize) -> Option<Rgb> {
        let solid: Vec<Rgb> = (0..8)
            .map(|i| self.pixels[(row * 4 + i / 2) * self.width + col * 2 + i % 2])
            .filter_map(|(c, a)| (a >= 1.0).then_some(c))
            .collect();
        (solid.len() >= 4).then(|| mean(solid.into_iter()))
    }
    /// The cell at a column and row, or `None` when nothing covers it.
    pub fn glyph(&self, col: u16, row: u16) -> Option<Glyph> {
        let pixels: [(Rgb, Coverage); 8] = std::array::from_fn(|i| {
            let (x, y) = (col as usize * 2 + i % 2, row as usize * 4 + i / 2);
            let (c, a) = self.pixels[y * self.width + x];
            let coverage = if a >= 1.0 {
                Coverage::Solid
            } else if a > dither(x, y) {
                Coverage::Dot
            } else {
                Coverage::None
            };
            (c, coverage)
        });
        if self.whole {
            let covered = pixels.iter().all(|p| p.1 == Coverage::Solid);
            return covered.then(|| Glyph {
                ch: ' ',
                fg: Color::Reset,
                bg: color(mean(pixels.iter().map(|p| p.0))),
                reversed: false,
            });
        }
        if self.still {
            return still(&pixels);
        }
        if pixels.iter().all(|p| p.1 != Coverage::None) {
            return Some(full(&pixels.map(|p| p.0)));
        }
        partial(&pixels)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Coverage {
    None,
    Dot,
    Solid,
}

/// 8×8 ordered-dither threshold.
fn dither(x: usize, y: usize) -> f32 {
    let mut v = 0;
    for bit in 0..3 {
        let (a, b) = (x >> bit & 1, y >> bit & 1);
        v = v << 2 | (a ^ b) << 1 | b;
    }
    (v as f32 + 0.5) / 64.0
}

/// A covered cell paints two colors: the pixels split into a light and a dark group.
fn full(pixels: &[Rgb; 8]) -> Glyph {
    let (light, dark, mask) = split(pixels);
    if (0..3).all(|i| (light[i] - dark[i]).abs() < 0.02) {
        return Glyph {
            ch: ' ',
            fg: Color::Reset,
            bg: color(mix(light, dark, 0.5)),
            reversed: false,
        };
    }
    let (ch, light, dark) = match block(mask) {
        Some((ch, false)) => (ch, light, dark),
        Some((ch, true)) => (ch, dark, light),
        None if blocks_fit(mask) => {
            let quarters: [Rgb; 4] = QUARTERS.map(|(i, j)| mix(pixels[i], pixels[j], 0.5));
            let (light, dark, mask) = split(&quarters);
            (QUADRANTS[mask as usize], light, dark)
        }
        None => (braille(mask), light, dark),
    };
    // Many fonts draw blocks shorter than the line. The background shows in the gap, so it
    // takes the color that meets the neighboring lines.
    let quarters = QUADRANTS.iter().position(|&c| c == ch);
    let (ch, light, dark) = match quarters {
        Some(q) if q.count_ones() > 2 => (QUADRANTS[15 - q], dark, light),
        _ => (ch, light, dark),
    };
    Glyph {
        ch,
        fg: color(light),
        bg: color(dark),
        reversed: false,
    }
}

/// A cell of a still picture: dots along its outline, and inside it the quadrant glyph that
/// looks right both where blocks fill the line and where they stop short of it.
fn still(pixels: &[(Rgb, Coverage); 8]) -> Option<Glyph> {
    /// How much of each pixel row a block glyph reaches in a font shorter than the line.
    const REACH: [f32; 4] = [0.56, 1.0, 1.0, 0.33];
    /// How much such fonts count against ones that fill the line.
    const SHORT: f32 = 0.9;
    /// A seam is easier to notice than a soft edge of the same size.
    const SEAM: f32 = 3.0;
    /// What a glyph must gain over a plain cell.
    const GAIN: f32 = 0.024;

    let solid = |i: &usize| pixels[*i].1 == Coverage::Solid;
    let mask: u32 = (0..8).filter(solid).map(|i| 1 << i).sum();
    let average = color(mean((0..8).filter(solid).map(|i| pixels[i].0)));
    let plain = |ch, fg, bg| Glyph {
        ch,
        fg,
        bg,
        reversed: false,
    };
    match mask.count_ones() {
        0 => return None,
        1..=5 => return Some(plain(braille(mask), average, Color::Reset)),
        6..=7 => return Some(plain(' ', Color::Reset, average)),
        _ => {}
    }
    let fit = |quarters: usize| {
        // Each pixel's color and how much of it the glyph and the background paint.
        let parts: [(Rgb, f32, f32); 8] = std::array::from_fn(|i| {
            let drawn = quarters >> (i / 4 * 2 + i % 2) & 1 == 1;
            let glyph = if drawn {
                1.0 - SHORT * (1.0 - REACH[i / 2])
            } else {
                0.0
            };
            (pixels[i].0, glyph, 1.0 - glyph)
        });
        let blend = |weight: fn(&(Rgb, f32, f32)) -> f32| {
            let total = parts.iter().map(weight).sum::<f32>().max(1e-6);
            let channel = |k: usize| parts.iter().map(|p| p.0[k] * weight(p)).sum::<f32>();
            std::array::from_fn(|k| channel(k) / total)
        };
        let (fg, bg): (Rgb, Rgb) = (blend(|p| p.1), blend(|p| p.2));
        let error = |(i, (c, glyph, behind)): (usize, &(Rgb, f32, f32))| {
            let seam = SHORT * (1.0 - REACH[i / 2]) * (SEAM - 1.0);
            glyph * distance(*c, fg) + (behind + seam) * distance(*c, bg)
        };
        let error: f32 = parts.iter().enumerate().map(error).sum();
        let gain = if quarters == 0 { 0.0 } else { GAIN };
        (error + gain, quarters, fg, bg)
    };
    let best = (0..15).map(fit).min_by(|a, b| a.0.total_cmp(&b.0));
    best.map(|(_, quarters, fg, bg)| match quarters {
        0 => plain(' ', Color::Reset, color(bg)),
        _ => plain(QUADRANTS[quarters], color(fg), color(bg)),
    })
}

/// A partly covered cell never paints a background, since the terminal's is unknown.
fn partial(pixels: &[(Rgb, Coverage); 8]) -> Option<Glyph> {
    let lit = |c: Coverage| c != Coverage::None;
    let mask = (0..8).map(|i| u32::from(lit(pixels[i].1)) << i).sum();
    if mask == 0 {
        return None;
    }
    let fg = color(mean(pixels.iter().filter(|p| lit(p.1)).map(|p| p.0)));
    // Haze stays dots; only solid shapes get block edges.
    let haze = pixels.iter().any(|p| p.1 == Coverage::Dot);
    let ch = match block(mask) {
        _ if haze => braille(mask),
        Some((ch, false)) => ch,
        _ if blocks_fit(mask) && mask.count_ones() > 4 => {
            let quarter =
                |k: usize| usize::from(mask >> QUARTERS[k].0 & 1 | mask >> QUARTERS[k].1 & 1 != 0);
            QUADRANTS[(0..4).map(|k| quarter(k) << k).sum::<usize>()]
        }
        _ => braille(mask),
    };
    // Fonts often draw blocks shorter than the line, so a mostly filled cell is filled by
    // its background and the empty part is the glyph.
    let filled = QUADRANTS.iter().position(|&c| c == ch);
    let filled = filled.filter(|q| q.count_ones() > 2);
    Some(Glyph {
        ch: filled.map_or(ch, |q| QUADRANTS[15 - q]),
        fg,
        bg: Color::Reset,
        reversed: filled.is_some(),
    })
}

/// Two-means clustering seeded with the most distant pair; the mask marks the light group.
fn split(colors: &[Rgb]) -> (Rgb, Rgb, u32) {
    let (mut light, mut dark, mut widest) = (colors[0], colors[0], -1.0);
    for (i, &a) in colors.iter().enumerate() {
        for &b in &colors[..i] {
            let d = distance(a, b);
            if d > widest {
                (light, dark, widest) = (a, b, d);
            }
        }
    }
    if luminance(light) < luminance(dark) {
        std::mem::swap(&mut light, &mut dark);
    }
    let mut mask = 0;
    for _ in 0..2 {
        let is_light = |c: Rgb| distance(c, light) < distance(c, dark);
        mask = colors
            .iter()
            .enumerate()
            .map(|(i, &c)| u32::from(is_light(c)) << i)
            .sum();
        let group = |bit: u32| {
            let members = colors.iter().enumerate();
            mean(
                members
                    .filter(|(i, _)| mask >> i & 1 == bit)
                    .map(|(_, &c)| c),
            )
        };
        if mask != 0 {
            (light, dark) = (group(1), group(0));
        }
    }
    (light, dark, mask)
}

const QUADRANTS: [char; 16] = [
    ' ', '▘', '▝', '▀', '▖', '▌', '▞', '▛', '▗', '▚', '▐', '▜', '▄', '▙', '▟', '█',
];
/// The two pixels in each quadrant.
const QUARTERS: [(usize, usize); 4] = [(0, 2), (1, 3), (4, 6), (5, 7)];

/// A block element that draws the mask exactly; `true` when its two colors must swap.
fn block(mask: u32) -> Option<(char, bool)> {
    match mask {
        0xc0 => Some(('▂', false)),
        0xfc => Some(('▆', false)),
        0x3f => Some(('▂', true)),
        0x03 => Some(('▆', true)),
        _ if split_quarters(mask) == 0 => {
            let bits = (0..4).map(|k| ((mask >> QUARTERS[k].0 & 1) as usize) << k);
            Some((QUADRANTS[bits.sum::<usize>()], false))
        }
        _ => None,
    }
}
fn split_quarters(mask: u32) -> usize {
    let split = |&&(i, j): &&(usize, usize)| mask >> i & 1 != mask >> j & 1;
    QUARTERS.iter().filter(split).count()
}
/// Whether quadrants draw the mask more faithfully than dots, which cover only part of
/// each pixel they light.
fn blocks_fit(mask: u32) -> bool {
    split_quarters(mask) as f32 * 0.5 < mask.count_ones() as f32 * 0.3
}
fn braille(mask: u32) -> char {
    const DOTS: [u32; 8] = [0x01, 0x08, 0x02, 0x10, 0x04, 0x20, 0x40, 0x80];
    let dots: u32 = (0..8).filter(|i| mask >> i & 1 == 1).map(|i| DOTS[i]).sum();
    char::from_u32(0x2800 + dots).expect("braille block")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn canvas(pixels: [(Rgb, f32); 8]) -> Canvas {
        let mut canvas = Canvas::new(1, 1);
        canvas.pixels.copy_from_slice(&pixels);
        canvas
    }

    #[test]
    fn uncovered_cells_are_left_alone_and_partial_cells_keep_the_terminal_background() {
        let white = ([1.0; 3], 1.0);
        let none = ([0.0; 3], 0.0);
        assert_eq!(canvas([none; 8]).glyph(0, 0), None);
        let half = canvas([none, none, none, none, white, white, white, white]);
        let expected = Glyph {
            ch: '▄',
            fg: Color::Rgb(255, 255, 255),
            bg: Color::Reset,
            reversed: false,
        };
        assert_eq!(half.glyph(0, 0), Some(expected));
        // Mostly filled: the background fills the line's full height, the hole is the glyph.
        let most = canvas([none, white, none, white, white, white, white, white]);
        let glyph = most.glyph(0, 0).unwrap();
        assert_eq!((glyph.ch, glyph.reversed), ('▘', true));
    }

    #[test]
    fn solid_edges_use_blocks_and_fine_detail_uses_dots() {
        let (light, dark) = (([1.0; 3], 1.0), ([0.0; 3], 1.0));
        let mut top = [dark; 8];
        top[..2].fill(light);
        let edge = canvas(top).glyph(0, 0).unwrap();
        assert_eq!((edge.ch, edge.fg), ('▆', Color::Rgb(0, 0, 0)));
        let mut speck = [dark; 8];
        speck[3] = light;
        assert_eq!(canvas(speck).glyph(0, 0).unwrap().ch, '⠐');
    }

    #[test]
    fn still_pictures_have_dotted_outlines_and_no_seams_in_solid_areas() {
        let (blue, none) = (([0.1, 0.4, 0.9], 1.0), ([0.0; 3], 0.0));
        let still = |pixels| {
            let mut canvas = canvas(pixels);
            canvas.still = true;
            canvas.glyph(0, 0).unwrap()
        };
        let outline = still([none, none, none, none, none, blue, blue, blue]);
        assert_eq!((outline.ch, outline.bg), ('⣠', Color::Reset));
        let inside = still([blue; 8]);
        assert_eq!((inside.ch, inside.bg), (' ', color(blue.0)));
    }
}
