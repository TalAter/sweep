//! The welcome screen's opening: an installer's source floods the terminal, and a curling
//! broom scrubs it away to uncover the finished card. Every frame is a pure function of
//! time, so dropped frames cost nothing.
mod art;
mod broom;
mod house;
mod math;
mod raster;
mod script;

use crate::tui::Appearance;
use broom::LAND;
use math::{noise, smooth, steps};
use raster::{Canvas, Rgb, color, hex, mix};
use ratatui::{buffer::Buffer, layout::Rect, style::Color, style::Modifier};
use script::Wall;
use std::rc::Rc;

/// When the stone stops on the button and a shine runs across the logo.
const SHINE: f32 = 5.15;
/// From here the whole card can be read, so keys answer it.
pub(super) const READABLE: f32 = broom::LEAVE + 0.2;
/// Seconds until the welcome card is complete and nothing moves.
pub(super) const END: f32 = SHINE + 0.6;

/// The house's place on the card and the middle of the logo, in fractional cells from the
/// screen's corner; the radius is in rows.
#[derive(Clone, Copy)]
pub(super) struct Place {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub logo: (f32, f32),
    /// Whether the house stays on the card once the intro is over.
    pub rests: bool,
}

struct Tones {
    text: Rgb,
    alarm: Rgb,
    hot: Rgb,
    heat: Rgb,
    ice: Rgb,
    deep: Rgb,
    dim_blue: Rgb,
    dim_red: Rgb,
    blue: Rgb,
    white: Rgb,
    red: Rgb,
    gold: Rgb,
    shade: Rgb,
    shadow: f32,
    /// A guess at the terminal's background, only used to fade text toward it.
    ground: Rgb,
}

fn tones(light: bool, limited: bool) -> Tones {
    // In the 256-color cube the dark ice must be pure blue, or it rounds to green.
    let [ice, deep, dim_blue, dim_red, heat] = match (light, limited) {
        (false, false) => [0x12304f, 0x0c1a2c, 0x1b4f8c, 0x8a2a3c, 0x8fdcff],
        (false, true) => [0x00005f, 0x00005f, 0x005faf, 0x87005f, 0x87d7ff],
        (true, false) => [0xe3f0fb, 0xcfe3f5, 0x9cc7f0, 0xf3b8bd, 0xffffff],
        (true, true) => [0xd7ffff, 0xd7ffff, 0x87d7ff, 0xffd7d7, 0xffffff],
    }
    .map(hex);
    let [text, alarm, hot, blue, white, red, shade, ground] = if light {
        [
            0x8d97a8, 0xd8343f, 0x1d3557, 0x2060cc, 0xabc5d9, 0xc1374c, 0x5f86b5, 0xffffff,
        ]
    } else {
        [
            0x5c6a82, 0xe0444e, 0xe8f6ff, 0x2060cc, 0xabc5d9, 0xc1374c, 0x000000, 0x0d1017,
        ]
    }
    .map(hex);
    Tones {
        text,
        alarm,
        hot,
        heat,
        ice,
        deep,
        dim_blue,
        dim_red,
        blue: if limited { hex(0x005fff) } else { blue },
        white,
        red,
        gold: hex(0xf5ba4a),
        shade,
        shadow: if light { 0.45 } else { 0.62 },
        ground,
    }
}

/// Draws over a buffer that already holds the finished card. `elapsed` is the time into
/// the intro, or `None` for the settled house alone.
pub(super) fn draw(
    buf: &mut Buffer,
    area: Rect,
    place: Place,
    elapsed: Option<f32>,
    appearance: Appearance,
    color_level: u8,
    exact_blocks: bool,
) {
    let light = appearance == Appearance::Light;
    let tones = tones(light, color_level < 3);
    let place = Place {
        x: place.x - f32::from(area.x),
        y: place.y - f32::from(area.y),
        logo: (
            place.logo.0 - f32::from(area.x),
            place.logo.1 - f32::from(area.y),
        ),
        ..place
    };
    // The card only makes room for a house at a size it has a picture for.
    let columns = (place.radius * 4.0) as usize;
    let Some(picture) = art::picture(columns, color_level < 3, exact_blocks) else {
        return;
    };
    let Some(t) = elapsed.filter(|t| *t < END) else {
        if place.rests {
            let corner = (place.x - place.radius * 2.0, place.y - place.radius);
            picture.print(
                buf,
                area.x + corner.0 as u16,
                area.y + corner.1 as u16,
                exact_blocks,
            );
        }
        return;
    };
    let mut canvas = Canvas::new(area.width, area.height);
    let path = broom::Path::new(&canvas);
    let swept = path.swept(&canvas);
    // Midway between the logo and the middle of the screen, so the rings frame both.
    let stage = [
        place.logo.0 * 2.0,
        (place.logo.1 * 4.0 + path.height * 0.5) / 2.0,
    ];
    house::draw(
        &mut canvas,
        t,
        Some(&swept[..]),
        stage,
        place,
        picture,
        &tones,
    );
    // Once the house has its final size it is drawn as it will rest.
    canvas.whole = !exact_blocks && t >= house::SETTLED;
    let mut frame = Frame {
        cols: area.width as usize,
        rows: area.height as usize,
        texts: vec![None; area.area() as usize],
        canvas,
        path,
        swept,
        tones,
        light,
        t,
    };
    let card = frame.card_blocks(buf, area, place);
    let wall = Wall::at(t, frame.cols, frame.rows);
    let flying = frame.debris(&wall);
    let cast = frame.path.visible(t).map(|broom| {
        let (shade, strength) = (frame.tones.shade, frame.tones.shadow);
        broom.draw(&mut frame.canvas, &frame.path, shade, strength)
    });
    let covered = |i: usize| {
        cast.as_ref().is_some_and(|cast| {
            let cover = (0..8).map(|n| cast.cover[frame.pixel(i, n)]);
            cover.sum::<f32>() > 1.6
        })
    };
    let covered: Vec<bool> = (0..frame.texts.len()).map(covered).collect();
    for letter in card {
        frame.put(letter, &covered);
    }
    frame.wall(&wall, cast.as_ref().map(|cast| &cast.shadow[..]), &covered);
    for letter in flying {
        frame.put(letter, &covered);
    }
    let clean = |i: usize| frame.clean_at(i) <= t;
    compose(buf, area, &frame.canvas, &frame.texts, clean, true);
}

/// Rounds a color to 64 levels a channel. Nobody sees it in motion, and a cell whose color
/// rounds to what is already on screen is not sent again.
fn coarse(color: Color) -> Color {
    let round = |v: u8| (v.saturating_add(2) & 0xfc) | v >> 6;
    match color {
        Color::Rgb(r, g, b) => Color::Rgb(round(r), round(g), round(b)),
        other => other,
    }
}

#[derive(Clone, Copy)]
struct Text {
    cell: usize,
    ch: char,
    color: Rgb,
    /// Below 1 the text fades into whatever is behind it.
    strength: f32,
    bold: bool,
}

/// Writes text, then pixels; cells with neither keep the card if it has been uncovered.
fn compose(
    buf: &mut Buffer,
    area: Rect,
    canvas: &Canvas,
    texts: &[Option<Text>],
    uncovered: impl Fn(usize) -> bool,
    moving: bool,
) {
    for row in 0..area.height {
        for col in 0..area.width {
            let i = row as usize * area.width as usize + col as usize;
            let cell = &mut buf[(area.x + col, area.y + row)];
            if let Some(text) = texts.get(i).copied().flatten() {
                cell.reset();
                let backdrop = canvas.backdrop(col as usize, row as usize);
                cell.set_char(text.ch).set_fg(color(text.color));
                cell.set_bg(backdrop.map_or(Color::Reset, color));
                cell.modifier.set(Modifier::BOLD, text.bold);
            } else if let Some(glyph) = canvas.glyph(col, row) {
                cell.reset();
                cell.set_char(glyph.ch).set_fg(glyph.fg).set_bg(glyph.bg);
                cell.modifier.set(Modifier::REVERSED, glyph.reversed);
            } else if !uncovered(i) {
                cell.reset();
            } else {
                continue;
            }
            if moving {
                (cell.fg, cell.bg) = (coarse(cell.fg), coarse(cell.bg));
            }
        }
    }
}

/// One moment of the intro while it is being drawn.
struct Frame {
    cols: usize,
    rows: usize,
    canvas: Canvas,
    /// Text over the canvas, one slot per cell.
    texts: Vec<Option<Text>>,
    path: broom::Path,
    /// When each pixel was swept.
    swept: Rc<[f32]>,
    tones: Tones,
    light: bool,
    t: f32,
}

impl Frame {
    /// The index of pixel `n` (0–7) of a cell.
    fn pixel(&self, cell: usize, n: usize) -> usize {
        (cell / self.cols * 4 + n / 2) * self.canvas.width + cell % self.cols * 2 + n % 2
    }
    /// When the middle of a cell was swept.
    fn clean_at(&self, cell: usize) -> f32 {
        self.swept[self.pixel(cell, 5)]
    }
    fn put(&mut self, text: Text, covered: &[bool]) {
        if covered[text.cell] {
            return;
        }
        let (col, row) = (text.cell % self.cols, text.cell / self.cols);
        let behind = self.canvas.backdrop(col, row).unwrap_or(self.tones.ground);
        self.texts[text.cell] = Some(Text {
            color: mix(behind, text.color, text.strength.clamp(0.0, 1.0)),
            ..text
        });
    }

    /// Paints the card's solid blocks into the canvas, so light and the broom's shadow
    /// cross them, and returns the rest of its text.
    fn card_blocks(&mut self, buf: &Buffer, area: Rect, place: Place) -> Vec<Text> {
        let white = if self.light {
            self.tones.heat
        } else {
            [1.0; 3]
        };
        let mut texts = Vec::new();
        for cell in 0..self.texts.len() {
            let (col, row) = (cell % self.cols, cell / self.cols);
            let source = &buf[(area.x + col as u16, area.y + row as u16)];
            let Some(ch) = source.symbol().chars().next().filter(|c| *c != ' ') else {
                continue;
            };
            let Color::Rgb(r, g, b) = source.fg else {
                if self.clean_at(cell) <= self.t {
                    texts.push(Text {
                        cell,
                        ch,
                        color: if self.light { [0.0; 3] } else { [1.0; 3] },
                        strength: 1.0,
                        bold: source.modifier.contains(Modifier::BOLD),
                    });
                }
                continue;
            };
            let base = [r, g, b].map(|v| f32::from(v) / 255.0);
            let fade = smooth(SHINE, SHINE - 0.4, self.t);
            let warm = |since: f32| (-(self.t - since) * 2.6).exp() * 0.8 * fade;
            if ch == '█' {
                // The shine leaves the stone and crosses the logo toward the left.
                let travel = (self.t - SHINE) / (END - SHINE) * (place.x * 2.0 + 30.0);
                for n in 0..8 {
                    let i = self.pixel(cell, n);
                    if self.swept[i] > self.t {
                        continue;
                    }
                    let x = (col * 2 + n % 2) as f32 + (row * 4 + n / 2) as f32 * 0.7;
                    let offset = x - (place.x * 2.0 + 20.0 - travel);
                    let shine = if self.t > SHINE {
                        (-(offset / 7.0).powi(2)).exp() * 0.9
                    } else {
                        0.0
                    };
                    let light = warm(self.swept[i]).max(shine);
                    // Neither the stone nor anything else on the ice hides the logo.
                    self.canvas.pixels[i] = (mix(base, white, light), 1.0);
                }
            } else if self.clean_at(cell) <= self.t {
                texts.push(Text {
                    cell,
                    ch,
                    color: mix(base, self.tones.hot, warm(self.clean_at(cell))),
                    strength: 1.0,
                    bold: source.modifier.contains(Modifier::BOLD),
                });
            }
        }
        texts
    }

    /// Letters knocked loose: most tumble as glyphs, the rest crumble into dots.
    fn debris(&mut self, wall: &Wall) -> Vec<Text> {
        let (width, height) = (self.path.width, self.path.height);
        let speed = width / 200.0;
        let mut flying = Vec::new();
        for (row, letters) in wall.rows.iter().enumerate() {
            for (col, letter) in letters.iter().enumerate() {
                let since = self.clean_at(row * self.cols + col);
                if letter.ch == ' ' || since > self.t {
                    continue;
                }
                let age = self.t - since;
                let random = |n: i32| noise(col as i32 * 13 + n * 101, row as i32 * 7 + n);
                let alarm = if letter.alarming { 0.3 } else { 0.0 };
                let life = 0.30 + 1.2 * random(1).powi(2) + alarm;
                if age > life {
                    continue;
                }
                // Shoved along in a bank ahead of the bristles, then let go at their speed.
                let ride = 0.16 * random(10).powi(2);
                let from = self.path.contact(since);
                let broom = self.path.broom((since + ride).min(self.t));
                let lead = (broom.velocity[1] / height * 1.2).clamp(-1.0, 1.0);
                let bank = if lead > 0.0 { 0.12 } else { 0.24 } + 0.14 * random(11);
                let front = lead * self.path.head * bank * (age / 0.05).min(1.0);
                let free = (age - ride).max(0.0);
                let kick = 0.25 + 1.5 * random(3).powi(2);
                let side = (random(4) - 0.5) * 2.0;
                let vx = broom.velocity[0] * 0.5 + (side * 150.0 * (0.4 + kick) + 45.0) * speed;
                let vy = broom.velocity[1] * kick + (random(5) - 0.5) * 120.0 * speed;
                let drag = 3.2 + 2.0 * random(2);
                let carry = (1.0 - (-drag * free).exp()) / drag;
                let wind = 70.0 * speed * free * free;
                let flutter = 3.0 * (free * 7.0 + random(6) * 6.0).sin() * free;
                let x =
                    col as f32 * 2.0 + 1.0 + broom.at[0] - from[0] + vx * carry + wind + flutter;
                let y = row as f32 * 4.0 + 2.0 + broom.at[1] - from[1] + front + vy * carry
                    - wind * 0.25;
                if x < 0.0 || y < 0.0 || x >= width || y >= height {
                    continue;
                }
                let fade = 1.0 - age / life;
                let (base, flash) = if letter.alarming {
                    (self.tones.alarm, 0.3)
                } else {
                    (mix(self.tones.text, self.tones.hot, 0.55), 0.8)
                };
                let color = mix(base, self.tones.hot, (-age * 7.0).exp() * flash);
                let cell = y as usize / 4 * self.cols + x as usize / 2;
                if random(7) < 0.62 && age < life * 0.8 {
                    let turned = (age * (5.0 + 9.0 * random(8)) + random(9)) as i32 % 2 == 1;
                    flying.push(Text {
                        cell,
                        ch: if turned { tumble(letter.ch) } else { letter.ch },
                        color,
                        strength: fade * 1.5,
                        bold: letter.alarming,
                    });
                } else if self.clean_at(cell) <= self.t {
                    self.canvas.blend(x, y, color, fade * 0.9);
                }
            }
        }
        flying
    }

    /// The script that is still standing, shaken by the broom's landing.
    fn wall(&mut self, wall: &Wall, shadow: Option<&[f32]>, covered: &[bool]) {
        let (t, speed) = (self.t, self.path.width / 200.0);
        let broom = self.path.visible(t);
        let menace = smooth(script::FLOOD.1 - 0.3, script::FLOOD.1, t);
        for (row, letters) in wall.rows.iter().enumerate() {
            for (col, letter) in letters.iter().enumerate() {
                let cell = row * self.cols + col;
                if letter.ch == ' ' || self.clean_at(cell) <= t {
                    continue;
                }
                let line = row as i32 - wall.prompt_row;
                if line == 0 {
                    let color = if col == 0 {
                        self.tones.gold
                    } else {
                        self.tones.hot
                    };
                    let text = Text {
                        cell,
                        ch: letter.ch,
                        color,
                        strength: 1.0,
                        bold: true,
                    };
                    self.put(text, covered);
                    continue;
                }
                let fresh = (-(wall.printed - line) as f32 * 0.35).exp() * (1.0 - menace);
                let (mut quake, mut near) = (0.0, 0.0);
                if let Some(broom) = broom {
                    let (x, y) = (col as f32 * 2.0, row as f32 * 4.0);
                    let distance = (x - broom.at[0]).hypot(y - broom.at[1]);
                    let head = self.path.head;
                    near = smooth(head * 0.95, head * 0.4, distance) * 0.35;
                    if t > LAND {
                        let wave = (distance / speed - (t - LAND) * 380.0) / 12.0;
                        quake = (-wave * wave).exp() * smooth(0.6, 0.2, t - LAND);
                    }
                }
                let (base, strength) = if letter.alarming {
                    let red = 0.45 + 0.55 * steps(menace, 4.0);
                    (mix(self.tones.text, self.tones.alarm, red), 0.95)
                } else {
                    let grain = 0.60 + 0.40 * noise(line, col as i32 / 9);
                    (self.tones.text, grain)
                };
                let shadow = shadow.map_or(0.0, |shadow| shadow[self.pixel(cell, 5)]);
                let text = Text {
                    cell,
                    ch: letter.ch,
                    color: mix(base, self.tones.hot, steps(fresh.max(quake).max(near), 6.0)),
                    strength: strength * (1.0 - 0.75 * steps(shadow, 4.0)),
                    bold: letter.alarming,
                };
                self.put(text, covered);
            }
        }
        if let Some(col) = wall.cursor {
            let text = Text {
                cell: wall.prompt_row as usize * self.cols + col,
                ch: '█',
                color: self.tones.hot,
                strength: 0.9,
                bold: false,
            };
            self.put(text, covered);
        }
    }
}

/// A letter caught mid-tumble: its upside-down or turned partner.
fn tumble(ch: char) -> char {
    const PAIRS: [char; 40] = [
        'b', 'q', 'd', 'p', 'n', 'u', 'M', 'W', 'm', 'w', '6', '9', '(', ')', '[', ']', '{', '}',
        '<', '>', '/', '\\', '-', '|', '\'', '.', '"', '_', 'A', 'V', 'a', 'e', 'y', 'h', '7', 'L',
        ';', ':', 't', '+',
    ];
    PAIRS
        .iter()
        .position(|&p| p == ch)
        .map_or(ch, |i| PAIRS[i ^ 1])
}
