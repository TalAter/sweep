//! The curling broom: its scrubbing path, what it has cleaned, and how it is drawn.
use super::math::{Point, noise, rounded_box, segment, smooth};
use super::raster::{Canvas, Rgb, hex, mix, scale};
use std::{cell::RefCell, f32::consts::PI, rc::Rc};

pub(super) const LAND: f32 = 1.70;
pub(super) const LEAVE: f32 = 4.00;
pub(super) const STROKES: f32 = 7.0;
const DROP: f32 = 0.22;
const EXIT: f32 = 0.5;

/// The broom's motion for one canvas size, in pixels.
pub(super) struct Path {
    pub width: f32,
    pub height: f32,
    /// Width of the broom head.
    pub head: f32,
}

#[derive(Clone, Copy)]
pub(super) struct Broom {
    /// Where the bristles touch.
    pub at: Point,
    pub velocity: Point,
    hand: Point,
    tilt: f32,
    /// Height above the ice; 0 is contact.
    lift: f32,
}

impl Path {
    pub fn new(canvas: &Canvas) -> Self {
        let (width, height) = (canvas.width as f32, canvas.height as f32);
        Self {
            width,
            height,
            head: (width * 0.29).min(height * 0.62),
        }
    }
    /// Contact point while scrubbing: up-and-down strokes drifting right, speeding up.
    pub fn contact(&self, t: f32) -> Point {
        let u = ((t - LAND) / (LEAVE - LAND)).clamp(0.0, 1.0);
        let phase = STROKES * (0.80 * u + 0.20 * u * u) * PI;
        let inset = self.head * 0.19;
        let reach = self.height * 0.5 - self.head * 0.045;
        [
            inset + (self.width - 2.0 * inset) * u + self.head * 0.06 * (phase * 2.0).sin(),
            self.height * 0.5 - reach * phase.cos(),
        ]
    }
    pub fn broom(&self, t: f32) -> Broom {
        const DT: f32 = 0.004;
        let (a, b) = (self.contact(t - DT), self.contact(t + DT));
        let velocity = [(b[0] - a[0]) / (2.0 * DT), (b[1] - a[1]) / (2.0 * DT)];
        let fall = ((LAND - t) / DROP).max(0.0);
        let rise = ((t - LEAVE) / 0.34).max(0.0);
        let mut at = self.contact(t);
        at[0] += self.width * (fall * 0.10 + rise * rise * 0.75);
        at[1] += self.height * (rise * 0.06 - fall * fall * 0.55 - rise * rise * 0.35);
        Broom {
            at,
            velocity,
            hand: [
                at[0] + self.width * 0.34 + self.height * 0.12,
                self.height * 1.22 + (at[1] - self.height * 0.5) * 0.18,
            ],
            tilt: -0.10 + 0.00022 * velocity[1] * (200.0 / self.width).min(1.0) + 0.25 * rise,
            lift: (fall * fall).max(rise).min(1.6),
        }
    }
    /// The broom when it is on screen at `t`.
    pub fn visible(&self, t: f32) -> Option<Broom> {
        (t > LAND - DROP && t < LEAVE + EXIT).then(|| self.broom(t))
    }
    /// When each pixel is first swept. Every frame needs the whole map, so the last one is
    /// kept until the size changes.
    pub fn swept(&self, canvas: &Canvas) -> Rc<[f32]> {
        type Map = ((usize, usize), Rc<[f32]>);
        thread_local!(static LAST: RefCell<Option<Map>> = const { RefCell::new(None) });
        let size = (canvas.width, canvas.height);
        LAST.with_borrow_mut(|last| match last {
            Some((of, map)) if *of == size => map.clone(),
            _ => {
                let map: Rc<[f32]> = self.sweep(size).into();
                *last = Some((size, map.clone()));
                map
            }
        })
    }
    fn sweep(&self, (width, height): (usize, usize)) -> Vec<f32> {
        const STEP: f32 = 1.0 / 150.0;
        let mut when = vec![LEAVE; width * height];
        let (half, depth) = (self.head * 0.5, self.head * 0.085);
        let clip = |v: f32, max: usize| (v.max(0.0) as usize).min(max);
        let wake = |broom: &Broom| clip(broom.at[0] - self.head * 0.62, width);
        let mut cleared = 0;
        let mut step = 0;
        loop {
            let now = LAND + step as f32 * STEP;
            if now > LEAVE {
                break;
            }
            step += 1;
            let broom = self.broom(now);
            let (sin, cos) = broom.tilt.sin_cos();
            let spread = depth + half * 0.3;
            for y in clip(broom.at[1] - spread, height)..clip(broom.at[1] + spread, height) {
                for x in
                    clip(broom.at[0] - half - 2.0, width)..clip(broom.at[0] + half + 2.0, width)
                {
                    let (dx, dy) = (x as f32 + 0.5 - broom.at[0], y as f32 + 0.5 - broom.at[1]);
                    let (u, v) = (dx * cos + dy * sin, dy * cos - dx * sin);
                    let ragged = half - 5.0 * noise(x as i32 * 3 + 7, y as i32 / 5).powi(2);
                    let pixel = &mut when[y * width + x];
                    if u.abs() < ragged && v.abs() < depth {
                        *pixel = pixel.min(now);
                    }
                }
            }
            // Whatever the bristles miss is carried off by the draught behind them.
            for x in cleared..wake(&broom) {
                for y in 0..height {
                    let pixel = &mut when[y * width + x];
                    *pixel = pixel.min(now);
                }
            }
            cleared = cleared.max(wake(&broom));
        }
        when
    }
}

/// Per-pixel strength of the broom itself and of its shadow.
pub(super) struct Cast {
    pub cover: Vec<f32>,
    pub shadow: Vec<f32>,
}

impl Broom {
    /// Paints the broom. Its shadow only darkens pixels that are already covered, since
    /// elsewhere the terminal's own background shows.
    pub fn draw(&self, canvas: &mut Canvas, path: &Path, shade: Rgb, strength: f32) -> Cast {
        let length = path.head * (1.0 + 0.45 * self.lift);
        let half = length * 0.5;
        let (sin, cos) = self.tilt.sin_cos();
        let at = [self.at[0], self.at[1] - length * (0.03 + 0.25 * self.lift)];
        let neck = [at[0] + sin * length * 0.10, at[1] - cos * length * 0.10];
        let drop = [
            length * (0.05 + 0.35 * self.lift),
            length * (0.07 + 0.5 * self.lift),
        ];
        let blur = 2.0 + length * 0.12 * self.lift;
        let reach = (self.hand[0] - neck[0]).hypot(self.hand[1] - neck[1]);
        // The shaft thickens toward the viewer's hand.
        let shaft = |x: f32, y: f32| {
            let (along, offset, distance) = segment([x, y], neck, self.hand);
            let radius = length * (0.034 + 0.05 * along);
            (along * reach, offset / radius, distance - radius)
        };
        let local = |x: f32, y: f32| {
            let (dx, dy) = (x - at[0], y - at[1]);
            [dx * cos + dy * sin, dy * cos - dx * sin]
        };
        let mut cast = Cast {
            cover: vec![0.0; canvas.pixels.len()],
            shadow: vec![0.0; canvas.pixels.len()],
        };
        for (i, pixel) in canvas.pixels.iter_mut().enumerate() {
            let x = (i % canvas.width) as f32 + 0.5;
            let y = (i / canvas.width) as f32 + 0.5;
            let [u, v] = local(x - drop[0], y - drop[1]);
            let head = rounded_box([u, v + length * 0.02], [half, length * 0.15], length * 0.05);
            let (along, _, edge) = shaft(x - drop[0] * 1.2 - 2.0, y - drop[1] * 1.2 - 2.0);
            let rod = smooth(2.0 + along * 0.04, -1.0, edge) * smooth(length * 2.4, 0.0, along);
            let shadow = smooth(blur, -blur, head).max(rod * 0.7);
            cast.shadow[i] = shadow;
            if pixel.1 >= 1.0 {
                pixel.0 = mix(pixel.0, shade, shadow * strength);
            }
            let (color, cover) = self.paint(local(x, y), shaft(x, y), path, length);
            cast.cover[i] = cover;
            if pixel.1 >= 1.0 {
                pixel.0 = mix(pixel.0, color, cover);
            } else if cover > 0.5 {
                *pixel = (color, 1.0);
            }
        }
        cast
    }
    /// Color and coverage at a point given in head coordinates and shaft coordinates.
    fn paint(
        &self,
        [u, v]: Point,
        (along, across, shaft): (f32, f32, f32),
        path: &Path,
        length: f32,
    ) -> (Rgb, f32) {
        let half = length * 0.5;
        let red = hex(0xf0434c);
        let mut out = ([0.0; 3], 0.0f32);
        let mut over = |color: Rgb, cover: f32| {
            if cover > 0.0 {
                let total = cover + out.1 * (1.0 - cover);
                out = (mix(out.0, color, cover / total), total);
            }
        };
        // Bristles flare toward the ice and lag behind the stroke.
        let push = (self.velocity[1] / (path.height * 4.0)).clamp(-1.0, 1.0);
        let drag = (-self.velocity[0] / (path.width * 1.2)).clamp(-1.0, 1.0);
        let f = (v / length + 0.01) / (0.155 - 0.05 * push);
        if (-0.1..1.1).contains(&f) {
            let u = u - drag * length * 0.06 * f * f;
            let tuft = (u / (1.0 + 0.10 * f) * 60.0 / length).floor() as i32;
            let side = half * (0.95 + 0.10 * f);
            let tip = 1.0 - 0.16 * noise(tuft, 3);
            let lit = 0.25 + 0.55 * f.clamp(0.0, 1.0) * (0.4 + 0.6 * noise(tuft, 8));
            over(
                mix(hex(0xc98f3c), hex(0xffe2a0), lit),
                smooth(side + 0.7, side - 0.7, u.abs()) * smooth(tip + 0.06, tip - 0.06, f),
            );
        }
        // Front face, then the lit top plate with its stripes.
        let front = [u, v + length * 0.045];
        let front = rounded_box(front, [half, length * 0.06], length * 0.02);
        over(scale(red, 0.62), smooth(0.6, -0.6, front));
        let plate = [u, v + length * 0.105];
        let plate = rounded_box(plate, [half, length * 0.065], length * 0.045);
        let plate = smooth(0.6, -0.6, plate);
        let lit = 1.0 - 0.18 * (u / half) + 0.25 * smooth(-length * 0.10, -length * 0.17, v);
        let sheen = 0.16 * smooth(-length * 0.12, -length * 0.16, v);
        over(mix(scale(red, lit), [1.0; 3], sheen), plate);
        let stripe = (u.abs() - half * 0.72).abs() - length * 0.018;
        over([0.98, 0.95, 0.92], smooth(0.8, -0.2, stripe) * plate);
        // Shaft: a pale tube with a gold ferrule and red bands.
        let place = along / length;
        let band = (0.42..0.50).contains(&place) || (0.54..0.57).contains(&place);
        let tube = match place {
            p if p < 0.16 => hex(0xf5ba4a),
            _ if band => red,
            _ => hex(0xdfe7f2),
        };
        let round = 1.0 - (across.clamp(-1.0, 1.0) - 0.35).powi(2);
        over(
            scale(tube, 0.50 + 0.55 * round.max(0.0)),
            smooth(0.6, -0.6, shaft),
        );
        out
    }
}
