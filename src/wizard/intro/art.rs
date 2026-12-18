//! The house and its stone as they rest on the welcome card: hand-tuned pictures, one
//! color per half cell.
use super::math::Point;
use super::raster::{Rgb, color, hex};
use ratatui::buffer::Buffer;
use std::sync::LazyLock;

/// A square picture. It is as many columns wide as it has pixels a side, and half as many
/// rows tall.
pub(super) struct Picture {
    size: usize,
    pixels: Vec<Option<Rgb>>,
}

struct Set {
    grained: Picture,
    plain: Picture,
}

static COMPACT_SET: LazyLock<Set> = LazyLock::new(|| Set::new(Picture::parse(&COMPACT)));
static HOUSE_SET: LazyLock<Set> = LazyLock::new(|| Set::new(Picture::parse(&HOUSE)));
static DOUBLE_SET: LazyLock<Set> = LazyLock::new(|| Set {
    grained: HOUSE_SET.grained.doubled(),
    plain: HOUSE_SET.plain.doubled(),
});
/// The house redrawn with twice the detail, for where it is shown at twice the size.
static FINE: LazyLock<Picture> = LazyLock::new(|| {
    let rows: Vec<&str> = include_str!("house72.txt").lines().collect();
    Picture::parse(&rows)
});

/// The picture for a house `columns` wide, if one is drawn at that size. `plain` drops the
/// grain, for terminals short of 24-bit color. `split` says cells can hold two pixels, which
/// the finest picture needs; without it the house is enlarged so each pixel fills a cell.
pub(super) fn picture(columns: usize, plain: bool, split: bool) -> Option<&'static Picture> {
    let set = match columns {
        24 => &*COMPACT_SET,
        36 => &*HOUSE_SET,
        72 if split && !plain => return Some(&FINE),
        72 => &*DOUBLE_SET,
        _ => return None,
    };
    Some(if plain { &set.plain } else { &set.grained })
}

impl Set {
    fn new(grained: Picture) -> Self {
        Self {
            plain: grained.merged(),
            grained,
        }
    }
}

impl Picture {
    /// Rows of `RRGGBB` per pixel; dots leave the card showing.
    fn parse(rows: &[&str]) -> Self {
        let pixel = |row: &str, x: usize| u32::from_str_radix(&row[x * 6..x * 6 + 6], 16).ok();
        let size = rows.len();
        let cells = rows
            .iter()
            .flat_map(|row| (0..size).map(move |x| pixel(row, x)));
        Self {
            size,
            pixels: cells.map(|c| c.map(hex)).collect(),
        }
    }

    /// Without the grain: each pixel becomes the average of every pixel like it, repeated
    /// until like pixels agree. Rounded to 256 colors, the grain would turn into speckles
    /// of unrelated colors.
    fn merged(&self) -> Self {
        let merge = |pixels: Vec<Option<Rgb>>| -> Vec<Option<Rgb>> {
            let average = |own: &Option<Rgb>| {
                let alike = pixels
                    .iter()
                    .flatten()
                    .filter(|c| far(Some(**c), *own) < 0.03);
                let (sum, count) = alike.fold(([0.0; 3], 0.0), |(sum, count), c| {
                    (std::array::from_fn(|k| sum[k] + c[k]), count + 1.0)
                });
                own.map(|_| sum.map(|v: f32| v / count))
            };
            pixels.iter().map(average).collect()
        };
        Self {
            size: self.size,
            pixels: (0..4).fold(self.pixels.clone(), |pixels, _| merge(pixels)),
        }
    }

    /// Every pixel as a block of four: at twice the size each pixel fills a whole cell.
    fn doubled(&self) -> Self {
        let size = self.size * 2;
        let pixel = |i: usize| self.pixels[i / size / 2 * self.size + i % size / 2];
        Self {
            size,
            pixels: (0..size * size).map(pixel).collect(),
        }
    }

    fn pixel(&self, x: i32, y: i32) -> Option<Rgb> {
        let inside = (0..self.size as i32).contains(&x) && (0..self.size as i32).contains(&y);
        inside
            .then(|| self.pixels[y as usize * self.size + x as usize])
            .flatten()
    }

    /// The pixel at `p`, in house radii from the picture's middle.
    pub(super) fn at(&self, p: Point) -> Option<Rgb> {
        let half = self.size as f32 / 2.0;
        self.pixel(
            (half + p[0] * half).floor() as i32,
            (half + p[1] * half).floor() as i32,
        )
    }

    /// Draws the picture with its corner at a cell. With `split`, a cell whose two pixels
    /// differ is a half block over a background; which half is the block is chosen for
    /// fonts that draw blocks shorter than the line, where a strip of background shows
    /// above an upper block and below a lower one. Without it, each cell covered by two
    /// pixels is filled with their average, which no font can break up.
    pub(super) fn print(&self, buf: &mut Buffer, left: u16, top: u16, split: bool) {
        for y in (0..self.size as i32).step_by(2) {
            for x in 0..self.size as i32 {
                let (upper, lower) = (self.pixel(x, y), self.pixel(x, y + 1));
                let position = (left + x as u16, top + y as u16 / 2);
                if !buf.area.contains(position.into()) {
                    continue;
                }
                let cell = &mut buf[position];
                if !split || upper == lower {
                    if let (Some(upper), Some(lower)) = (upper, lower) {
                        let both = std::array::from_fn(|k| (upper[k] + lower[k]) / 2.0);
                        cell.set_char(' ').set_bg(color(both));
                    }
                    continue;
                }
                let behind = cell.bg;
                let paint = |c: Option<Rgb>| c.map_or(behind, color);
                // The strip belongs to the other half; it shows least against the pixel it
                // touches in the next line when those match.
                let above = far(lower, self.pixel(x, y - 1)).min(far(lower, upper));
                let below = far(upper, self.pixel(x, y + 2)).min(far(upper, lower));
                if upper.is_some() && (lower.is_none() || above <= below) {
                    cell.set_char('▀').set_fg(paint(upper)).set_bg(paint(lower));
                } else {
                    cell.set_char('▄').set_fg(paint(lower)).set_bg(paint(upper));
                }
            }
        }
    }
}

/// How unlike two pixels are; bare background is unlike any color.
fn far(a: Option<Rgb>, b: Option<Rgb>) -> f32 {
    match (a, b) {
        (Some(a), Some(b)) => (0..3).map(|i| (a[i] - b[i]).powi(2)).sum(),
        (None, None) => 0.0,
        _ => 3.0,
    }
}

const COMPACT: [&str; 24] = [
    "................................................................................................................................................",
    "................................................2163d12265d61f5dc41f5ec72163d21f5cc42163d31f5ec7................................................",
    "....................................2161ce1e5bc02161ce1f5dc4205fc82266d91f5ec62162d02164d32060cb205fc92060ca1f5cc3..............................",
    "..............................1e5bc11f5cc32060cb1f5ec71e5bc12060ca1e5abf2162cf1f5dc41f5bc12162cf2060cb2265d62267da1f5cc2........................",
    "........................2164d42264d52163d22264d42368dcacc6dbb5cfe4b7d2e7a4bdd1b4cfe3b8d3e7b3cee22368db2265d52265d6205ec7205fca..................",
    "..................2060cb2061cd2164d31f5cc31e5abfa8c2d6b0cadea9c2d6a9c2d6a3bcd0aec8dcb7d2e7bad5e9aec8dc2061cc1f5cc32266d71e5bc02266d8............",
    "............2060cc2267db205fc92267dbabc5dab8d3e7b4cee3adc7dbabc5d9b7d2e6b5cfe3b5cfe39fb7cba9c3d6b0cadea3bbcf1e5abf2267db1e5abe1f5ec62163d2......",
    "............2060cb2267db1f5ec62267d9a8c1d5b2cde1a3bcd0a9c3d7c1374dbc374cce3a4fc1374cc0374cb4cfe3abc4d8a3bcd0b5d0e52163d22061cd1f5dc62266d7......",
    "......1f5ec72061ce1f5cc21f5cc3b1cbe0a2bbcfb0cadebb364bbc374cae3348b332474d6b8ea12e42b93349c3364baec8dcb7d2e7b3cde2a4bed2205fc82060cc1e5abe1f5dc6",
    "......1e5bc01e5bc12061cda9c3d8b3cde19fb8cba3bccfcf394fc8384d57789e527196476486425d7e37506e9a2d42b53449bad5e9b5d0e4b5d0e42162d0205fc82265d52060cc",
    "2266d91e5bc12162d0205fc8b8d3e7b0cadeabc5d9ba364bb8334857789ec1d8f0afc5dcfbe171f6d367909eab273c5783283cb43348b5d0e4a5bed1afc9de1f5dc5205ec72163d2",
    "2164d32266d72266d81f5cc2b9d4e9b6d1e5d03a50bf374c8f2a3e52719695a9c1ffeb78f6d469fadd8cf1d2856f79887b2539952b40aac4d8a9c2d6b5cfe4205ec71e5abe2266d9",
    "1f5ec62267db205fc81f5ec6a1bacebad5eac3384daf33484d6b8e476486fde285feecadffcf68e3a0398d33067a40280d1b2f71233796adc19eb6caa7c1d52162ce1f5dc41f5dc5",
    "1f5dc42060cb205fc92163d2b3cee2b0cadfc8384dbc354a651f33425d7effecacffd372b3631d8d3306be651e425169391528632033a0b9cda7c0d4a3bcd02162cf1f5dc52163d2",
    "2163d22265d62164d31f5dc5b0cadea5bed2abc5d9b9344971223637506e8a3b148c3509da8a34d57c2a2c3a51071527371528611f3399b1c4a2bbcf9fb7cc1f5cc32164d32267da",
    "2061cd205fca1e5abf1f5cc3b3cee3a8c2d5b5cfe4af334871233741172a273c576d7f934a597133415807152706132542172b7a25399eb6c9a3bbcf2164d32265d61f5dc42162ce",
    "......2060cb2061cd1f5cc32266d9b9d5e9b8d3e8a2bace992d427925392b1225100b1e0d1b2f01081a100b1d2a12245d6e81889db19eb5c8b6d1e62265d61e5abe1f5dc62267da",
    "......2060cb205fca1e5bc12162d0b7d2e7acc6daa7c1d495acc0962c40541c2f3815281f0f221c0e21381528571c307c91a497aec1b0cadea1bace2061cd2061cd1f5ec62368db",
    "............2267db2163d12163d11e5abfa4bdd2b8d3e8b4cfe39fb7cb8196aa718598697c8f7184987386997d92a59ab2c6a9c3d62162cf2060cc205ec72267da1f5dc6......",
    "............1f5dc42060cb1f5ec71e5abf1f5cc3a2bbd0b1cbdfa5bed29bb3c78da4b8899fb295acc091a7baa7c1d5a6bfd3b3cee22162d02163d21e59bd2060cc............",
    "........................2267da2060cc2162cf1e5abf1f5cc3aac4d8aec8dcafc9dea4bdd1a4bed2bad5eab7d2e71e59bd1e5bbf205fca1f5dc52060ca..................",
    "........................2163d22266d82265d62060cb2368dc2163d12264d42164d32060cb2163d11f5cc2205fc92161ce2061cc1f5cc22267da........................",
    "....................................2060cc2266d82266d82163d21f5cc32264d42162cf2264d42265d71f5ec72266d91f5dc41e5abf..............................",
    "..........................................2163d12164d31f5cc22162cf2265d52164d31e5abf1e5abf1f5bc11f5dc41e5abf....................................",
];

const HOUSE: [&str; 36] = [
    "........................................................................................................................................................................................................................",
    "........................................................................2163d12265d62265d71f5dc41f5ec72265d72163d21f5cc42266d72163d31f5ec72163d2........................................................................",
    "............................................................2162d11f5cc22163d12266d92060cc2161ce2162d02162d02266d92162cf2265d52267db1e5abf1e5bc02265d61e5abf............................................................",
    "................................................2060ca2161ce1e5bc01f5cc22161ce1f5dc41f5cc2205fc82266d92163d11f5ec62162d02266d92164d32060cb1e5abf205fc92060ca2164d31f5cc3................................................",
    "..........................................1e5bc12060cc1f5cc32060cb2265d71f5ec71e5bc12164d32060ca1e5abf205ec82162cf1f5dc41e59bd1f5bc12162cf2162cf2060cb2265d61e5abe2267da1f5cc2..........................................",
    "....................................2267db2060cb2164d41f5cc22266d8205fc91f5cc31f5ec62162cf2161ce205fc8205fc82265d51e5bc11f5ec71f5cc41f5ec61e59bd205fc92264d41f5bc11e5bc01f5dc52162ce....................................",
    "..............................2264d52164d42264d52264d52163d22264d42267da2368dcacc6dba9c3d7b5cfe4b7d2e7a4bed2a4bdd1b4cfe3aec9ddb8d3e7b3cee22266d82368db2265d52266d72265d6205ec72265d6205fca..............................",
    "........................2060cb2368dc2061cd2164d3205fc81f5cc31e5abfa1bacfa8c2d6b0cadeb8d3e8a9c2d6a9c2d6b1cbdfa3bcd0aec8dca6bfd2b7d2e7bad5e99db6caaec8dc2061cc2265d51f5cc32266d72163d21e5bc02266d8........................",
    "..................2266d82163d1205fca2061cd1e5bc12266d81e5abfa7c1d6a4bdd1bad5e9a0b9cdb0cade9eb7cab0cade9eb7caa9c2d6a5bed2a9c3d6aec8dc9fb7cbaec8dba8c1d5a8c2d62368db2163d22267da2060cc1f5bc1205fc9205fc8..................",
    "............2267da2060cc2267db1f5cc2205fc92267db1e5bc1abc5dab8d3e7a9c2d6b4cee3adc7dbbad5e9abc5d9b7d2e6a9c3d7b5cfe3b5cfe39eb6ca9fb7cba9c3d6a0b9ccb0cadea3bbcfaec8dc1e5abf2267db205fca1e5abe1f5ec61f5dc52163d2............",
    "............2267d92060cb2267db2163d21f5ec62267d9a0bacea8c1d5b2cde1a3bccfa3bcd0a9c3d7cf3a50c1374dbc374cc1374dce3a4fc1374cd63b51c0374cb4cfe39fb7cbabc4d8a3bcd0aac3d7b5d0e52163d22267da2061cd1f5dc62163d22266d7............",
    "......2163d11e5abe2164d32164d41f5dc5205fc8b6d1e6a0b9ccacc6dab1cbdfa1bacea7c0d4ce3a4fcb394fd73b51be374cb43449b33448b53449bb354bc4374dd93b52a6bfd3acc5d9acc6daa3bcd0aac4d7a3bcd01f5dc52162cf2265d61f5dc42162cf205ec7......",
    "......1f5ec71f5dc52061ce1f5cc22163d21f5cc3b1cbe0a0b9cca2bbcfb0cadea1bacebb364bbc374cb9354aae3348b33247b431474d6b8ea12e42ae3147b93349c3364bd0394faec8dcb7d2e7a8c1d5b3cde2a4bed22267da205fc82060cc1f5cc21e5abe1f5dc6......",
    "......1e5bc0205fca1e5bc12061cd1f5cc2a9c3d8b3cde1a2bbcf9fb8cba3bccfbc374ccf394fc8384db5324757789e5271964d6b8e476486425d7e3d577637506e9a2d42b73348b53449bad5e9a9c3d6b5d0e4b5d0e4b5d0e52162d0205fc81e5abf2265d52060cc......",
    "1e5bc12265d62061ce2162cf2265d62163d29eb7cca3bcd0b0cadfafcaded63b51d73a51af3448b7324857789e527196d7e5e995aac1aac0d899aec5a2b2be324a672d435f8e2a3e9b2e43c2364bafc9ddb5d0e4b4cfe39eb7cb2162ce2164d32162d02265d51f5dc61f5cc2",
    "2266d91e5bc1205fca2162d0205fc8a0b9ceb8d3e7b0cadeb0cadfabc5d9ba364bbf354bb8334857789e527196c1d8f0afc5dcffeb78fbe171f6d3677b8894909eab273c5722364f83283cb43348adc6dab5d0e4a5bed1a3bccfafc9de1f5dc52266d8205ec72163d21f5ec6",
    "2164d32266d72061cc2266d81f5cc2a4bed3b9d4e9b6d1e5a7c0d4d03a50bf374cbd354b8f2a3e527196d7e5e995a9c1ffeb78fbe171f6d469fadd8cfef4c1f1d2856f79881d2f477b2539952b40ac3246aac4d8a9c2d6a0b9ccb5cfe4205ec71f5cc21e5abe2266d92264d4",
    "205fca1e5bc11f5ec61f5dc41e5abfb8d3e8a1baceb8d3e7a9c3d7da3c52c9374db333487e253a4d6b8eacc1d9ffeb78fbe171fbde88fef0b7ffe397ffcb5dd68f3187381117293f561c3080273bb33247a7c0d4b2cde1a0b9ccaac3d82162ce1e5abf2061cd2060ca1f5cc2",
    "1f5ec62267db2164d3205fc81f5ec69eb7cca1bacebad5eaa5bed2c3384daf3348a12e434d6b8e4764869eb3cbfde285feecadffe7a2ffcf68e3a039a957178d33067a40281222370d1b2f7123378f2b3f96adc19eb6caa2bbcfa7c1d52162ce205ec71f5dc41f5dc52368db",
    "1f5dc42060cb2267db205fc92163d2a9c3d8b3cee2b0cadfa6c0d4c8384dbc354a8c2a3e651f33425d7ee9d499ffecacffd372eeae40b3631d8d33069d450fbe651e4251690d1b2f391528632033992c41a0b9cda7c0d49fb8cba3bcd02162cf2265d51f5dc52163d22266d8",
    "1f5ec7205fc81f5cc32162d02162cfa7c1d6b3cee2afcadeb9d4e9cc394ea83246912b406720343d5776f0c05cf4b948bd70238d3306963e0cbb6722d57c2a4c5c73394d68071527351427632034902b3f97aec2aec8dca2bbcfacc6da1f5dc52265d62162cf2061cd2266d9",
    "2163d22265d61e5bc12164d31f5dc5a3bcd1b0cadea5bed2a6c0d4abc5d9b934499c2d4271223637506e324a678a3b148c3509b76723da8a34d57c2a39475e2c3a51071527061325371528611f337a8ea199b1c4a2bbcfa4bdd09fb7cc1f5cc32162d02164d32267da2266d7",
    "2061cd205fca2162cf1e5abf1f5cc32162cfb3cee3a8c2d5a8c1d5b5cfe4af3348a72f4471233741172a2d435f273c576d7f9344546b4a5971334158394d68071527061325190e2042172b7a25397f94a79eb6c9a3bbcfafc9de2164d32265d61f5cc21f5dc42162ce1f5cc2",
    "......1e5bc12060cb2164d41f5dc51f5ec6b1cce1a7c1d5b7d2e6a0b9cdadc7dba8304586283d561d302c122522364f1d2f4717293f1222370d1b2f0715270613250b0a1c341427591d31788ca093aabd99b0c3b6d1e59db6ca1f5dc42266d92060cb1f5cc32162ce......",
    "......2060cb1e5bc02061cd1f5cc31e5bc12266d9b9d5e9a3bccfb8d3e8a2bace8ea5b8992d427925394b1a2d2b1225100b1e01081a0d1b2f01081a01081a100b1d2a12244b1a2d5d6e81889db19fb8cc9eb5c8b6d1e62162d02265d61e5abe2267da1f5dc62267da......",
    "......2060cb2163d3205fca1e5bc11f5ec62162d0b7d2e7b2cde1acc6daa7c1d4adc6db95acc0962c40742337541c2f3815282811241f0f221c0e21281124381528571c305e6f827c91a497aec1b2cce0b0cadea1bace2264d42061cd2061cd205ec71f5ec62368db......",
    "............2061ce2164d31e5bc02265d7205fca2060ccaac5d9a6bfd3b8d3e7a0b9cda9c2d7889eb2952b40712437662034521c2f521b2e531b2f5a1d30611f336f82957e92a68da3b79bb3c7a5bed2abc5da2163d21e5bc02061cd1e5bc01f5cc21f5cc2............",
    "............1f5dc42267db2163d12266d82163d11e5abf2162d0a4bdd2b8d3e8b6d1e5b4cfe39fb7cb8fa5b98196aa718598778a9e697c8f7184987386997386997d92a5a2bace9ab2c6a9c3d6a9c3d72162cf2060cc1e5abf205ec72267da2161ce1f5dc6............",
    "..................1f5dc42060cb1e5bc01f5ec71e5abf1e5bc11f5cc3a2bbd0a4bdd1b1cbdfa5bed2a8c1d59bb3c78da4b8859aae899fb295acc09cb5c891a7baa7c1d59db6c9a6bfd3b3cee2205fc82162d02163d22267da1e59bd2060cc2060cb..................",
    "........................2265d61e5bc11e5abf1e5abf205fc92162cf1f5cc3b7d2e7a0b9cda8c1d5b9d4e8a0b9cd9db6c9adc6dbaec8dca4bcd0a5bed2a9c3d7a4bdd1a6bfd4aac4d81f5cc31e5bbf2061cd2162d01e5abf2060cb1f5cc2........................",
    "..............................2061cd2267da2060cc2163d22162cf1e5abf1f5dc61f5cc3aac4d8b8d3e8aec8dcafc9deb8d3e7a4bdd1a4bed2a7c0d5bad5eab7d2e71f5cc31e59bd1e5bbf2266d9205fca1f5dc51e59bd2060ca..............................",
    "....................................2163d22266d82060cb2265d62060cb2267db2368dc2163d12267d92264d42164d3205ec82060cb2163d12162cf1f5cc2205fc91e5abe2161ce2061cc2161ce1f5cc22267da2266d7....................................",
    "..........................................1e5abf2061cd2266d82061cd1f5dc51f5ec61e5bc02061cd2163d1205fc91e5bc01f5dc52266d82264d4205fc92161ce205fc92164d32265d71f5dc41e5bc02164d4..........................................",
    "................................................2161ce2060cc2266d82061cd2266d82163d22060cb1f5cc32264d42060cb2162cf2264d42164d32265d71f5ec71f5ec62266d91f5dc41e5abe1e5abf................................................",
    "............................................................2163d11f5ec72164d31f5cc22162cf2162cf2265d52267db2164d31e5abf2267db1e5abf1f5bc1205ec71f5dc41e5abf............................................................",
    "........................................................................1f5cc31f5cc2205fca2162cf1e59bd1f5cc22162cf1e5bbf205fca2162cf2266d92060cb........................................................................",
];

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{layout::Rect, style::Color};

    #[test]
    fn without_split_cells_every_cell_is_one_color_or_untouched() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 36, 18));
        picture(36, false, false)
            .unwrap()
            .print(&mut buf, 0, 0, false);
        assert!(buf.content.iter().all(|cell| cell.symbol() == " "));
        // The middle is filled; the outline's half-covered cells are left to the card.
        assert_ne!(buf[(18, 9)].bg, Color::Reset);
        assert_eq!(buf[(12, 0)].bg, Color::Reset);
        assert_ne!(buf[(12, 1)].bg, Color::Reset);
    }

    #[test]
    fn every_pixel_is_printed_as_half_of_a_cell() {
        for columns in [24, 36, 72] {
            let picture = picture(columns, false, true).unwrap();
            let mut buf = Buffer::empty(Rect::new(0, 0, 76, 38));
            picture.print(&mut buf, 2, 1, true);
            for (i, expected) in picture.pixels.iter().enumerate() {
                let (x, y) = (i % picture.size, i / picture.size);
                let cell = &buf[(2 + x as u16, 1 + y as u16 / 2)];
                let shown = match cell.symbol() {
                    "▀" if y % 2 == 0 => cell.fg,
                    "▄" if y % 2 == 1 => cell.fg,
                    _ => cell.bg,
                };
                // Equal halves share one cell color.
                let expected = expected.map_or(Color::Reset, color);
                assert_eq!(shown, expected, "{columns}: {x},{y}");
            }
        }
    }

    #[test]
    fn at_twice_the_size_every_pixel_is_a_whole_cell() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 72, 36));
        picture(72, false, false)
            .unwrap()
            .print(&mut buf, 0, 0, true);
        assert!(buf.content.iter().all(|cell| cell.symbol() == " "));
        let house = picture(36, false, true).unwrap();
        let expected = house.pixel(18, 9).map(color).unwrap();
        assert_eq!(buf[(36, 9)].bg, expected);
        assert_eq!(buf[(37, 9)].bg, expected);
    }
}
