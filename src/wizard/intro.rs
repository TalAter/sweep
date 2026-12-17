//! The welcome screen's opening shot and the house it leaves in the card.
mod geometry;
mod raster;
mod scene;

use crate::tui::{self, Appearance};
use ratatui::{buffer::Buffer, layout::Rect, style::Color};

/// When the card starts to be swept in from the left, and for how long.
const CARD_IN: f32 = 5.35;
const CARD_SWEEP: f32 = 1.35;
/// Seconds until the shot has settled into the welcome card.
pub(super) const END: f32 = CARD_IN + CARD_SWEEP;

/// The house's place on the card, in fractional cells; the radius is in rows.
#[derive(Clone, Copy)]
pub(super) struct Place {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
}

/// Draws over a buffer that already holds the finished card. `elapsed` is the time into
/// the shot, or `None` for the settled house alone.
pub(super) fn draw(
    buf: &mut Buffer,
    area: Rect,
    place: Place,
    elapsed: Option<f32>,
    appearance: Appearance,
    color_level: u8,
) {
    let light = appearance == Appearance::Light;
    if let Some(t) = elapsed {
        sweep_in(buf, area, t, light);
    }
    let mut canvas = raster::Canvas::new(area.width, area.height);
    scene::draw(
        &mut canvas,
        elapsed.unwrap_or(END).min(END),
        scene::Theme {
            light,
            limited: color_level < 3,
        },
        scene::House {
            x: (place.x - f32::from(area.x)) * 2.0,
            y: (place.y - f32::from(area.y)) * 4.0,
            radius: place.radius * 4.0,
        },
    );
    for row in 0..area.height {
        for col in 0..area.width {
            if let Some(glyph) = canvas.glyph(col, row) {
                let cell = &mut buf[(area.x + col, area.y + row)];
                cell.reset();
                cell.set_char(glyph.ch).set_fg(glyph.fg).set_bg(glyph.bg);
            }
        }
    }
}

/// Uncovers the card behind a slanted front of frost that cools into its own colors.
fn sweep_in(buf: &mut Buffer, area: Rect, t: f32, light: bool) {
    const SLANT: f32 = 0.6;
    const FROST: f32 = 5.0;
    const GLOW: u16 = 18;
    let frost = if light {
        Color::Rgb(0x3f, 0x7f, 0xd0)
    } else {
        Color::Rgb(0xf2, 0xfa, 0xff)
    };
    let progress = ((t - CARD_IN) / CARD_SWEEP).clamp(0.0, 1.0);
    let eased = progress * progress * (3.0 - 2.0 * progress);
    let reach = f32::from(area.width) + f32::from(area.height) * SLANT + f32::from(GLOW);
    for row in 0..area.height {
        for col in 0..area.width {
            let cell = &mut buf[(area.x + col, area.y + row)];
            let behind = eased * reach - f32::from(col) - f32::from(row) * SLANT;
            if behind <= 0.0 {
                cell.reset();
                continue;
            }
            if behind < FROST && cell.symbol() != " " {
                let (x, y) = (u32::from(col), u32::from(row));
                let grain = ((x * 7 + y * 13) ^ (x * y)) % 5;
                cell.set_symbol(["·", "░", "∙", "▒", "░"][grain as usize]);
            }
            if behind < f32::from(GLOW) {
                cell.fg = tui::gradient(frost, cell.fg, behind as u16, GLOW);
            }
        }
    }
}
