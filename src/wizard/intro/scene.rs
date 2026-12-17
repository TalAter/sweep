//! A ray-traced curling shot: a stone curls down the sheet behind two brooms, the camera
//! cranes overhead while it settles on the button, then the house shrinks to its place
//! in the card. Every frame is a pure function of time, so dropped frames cost nothing.
use super::geometry::*;
use super::raster::{Canvas, Rgb, hex, mix};

/// When the stone comes to rest, and when the house moves into the card.
const REST: f32 = 4.7;
const SETTLE: (f32, f32) = (5.15, 6.15);

const HOUSE_RADIUS: f32 = 1.83;
const START: f32 = 12.5;
const OVERHEAD: f32 = 7.2;
const SWEEP_RATE: f32 = 19.0;

/// Where the house ends up, in canvas pixels.
#[derive(Clone, Copy)]
pub(super) struct House {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
}

#[derive(Clone, Copy)]
pub(super) struct Theme {
    pub light: bool,
    /// Keep to colors whose blends stay blue when reduced to the 256-color cube.
    pub limited: bool,
}

struct Tones {
    ice: Rgb,
    glow: Rgb,
    blue: Rgb,
    white: Rgb,
    red: Rgb,
    line: Rgb,
    frost: Rgb,
    dust: Rgb,
    /// Added to the ice where a frozen droplet catches the light.
    pebble: Rgb,
}

fn tones(theme: Theme) -> Tones {
    let [ice, glow, blue, white, red, line] = match (theme.light, theme.limited) {
        (false, false) => [0x0f2340, 0x3f7cc4, 0x2f78ea, 0xd6e6fa, 0xea4152, 0x6fb2ff],
        (false, true) => [0x00005f, 0x005faf, 0x005fff, 0xf4f4f4, 0xff005f, 0x5fafff],
        (true, false) => [0xcfe3f7, 0xffffff, 0x2a6fdb, 0xf7fbff, 0xe2394a, 0x5f9be0],
        (true, true) => [0xd7ffff, 0xffffff, 0x005fff, 0xffffff, 0xff005f, 0x5fafff],
    }
    .map(hex);
    Tones {
        ice,
        glow,
        blue,
        white,
        red,
        line,
        frost: hex(if theme.light { 0x9cc6f2 } else { 0xe8f6ff }),
        dust: hex(if theme.light { 0x3f7fd0 } else { 0xeaf6ff }),
        pebble: match (theme.light, theme.limited) {
            (false, false) => [0.5, 0.68, 0.9],
            (false, true) => [0.2, 0.5, 0.9],
            (true, _) => [-0.3, -0.17, -0.04],
        },
    }
}

#[derive(Clone, Copy)]
enum Material {
    Granite,
    Handle,
    Pad,
    Shaft(usize),
}

/// Sideways drift of the stone's path at distance `z`: it curls most as it slows.
fn path(z: f32) -> f32 {
    let remaining = (-z / START).clamp(0.0, 1.0);
    1.35 * (1.0 - (1.0 - remaining).powf(2.3))
}
fn stone_at(t: f32) -> Vec3 {
    let z = -START * (1.0 - (t / REST).min(1.0)).powf(1.9);
    [path(z), 0.0, z]
}

struct Broom {
    head: Vec3,
    top: Vec3,
    angle: f32,
}
/// How hard the sweepers are working, 0–1.
fn effort(t: f32) -> f32 {
    smooth(0.5, 1.3, t) * smooth(REST - 0.55, REST - 0.95, t)
}
fn stroke(i: usize, t: f32) -> f32 {
    t * SWEEP_RATE + i as f32 * 2.7
}
fn broom(i: usize, t: f32) -> Broom {
    let side = if i == 0 { -1.0 } else { 1.0 };
    let idle = (1.0 - effort(t)).powi(2);
    // The brooms overtake the stone on either side and leave off the sides of the sheet.
    let (away, back) = if t < REST / 2.0 {
        ((1.0 - effort(t)) * 1.5, idle * 5.0)
    } else {
        (idle * 4.5, 0.0)
    };
    let stone = stone_at(t);
    let swing = stroke(i, t).sin();
    let z = stone[2] + 0.72 + i as f32 * 0.42;
    let head = [
        path(z) + side * (0.10 + away) + 0.25 * swing,
        0.12 * away.min(1.0),
        z + away * 0.15 - back,
    ];
    let top = [
        lerp(stone[0], head[0], 0.75) + side * (0.95 + 0.1 * away) - 0.06 * swing,
        1.75,
        z + 0.55 - back,
    ];
    Broom {
        head,
        top,
        angle: 0.35 * side,
    }
}

/// Northern lights in view direction `d`: color and coverage.
fn aurora(d: Vec3, t: f32) -> (Rgb, f32) {
    if d[1] <= 0.0 || d[2] <= 0.05 {
        return ([0.0; 3], 0.0);
    }
    let (across, up) = (d[0] / d[2], d[1] / d[2]);
    let curtains = [(0x2fe6b0, 0x3a7bff, 0.05), (0x39c6ff, 0x9a5cff, 0.16)];
    let (mut color, mut total) = ([0.0; 3], 0.0);
    for (k, (hem, crown, base)) in curtains.into_iter().enumerate() {
        let k = k as f32;
        let fold = base
            + 0.05 * (across * 2.6 + t * 0.5 + k * 2.0).sin()
            + 0.03 * (across * 6.1 - t * 0.8 + k).sin();
        let height = 0.34 + 0.12 * (across * 3.3 + t * 0.37 + k * 4.0).sin();
        let h = (up - fold) / height;
        let strength = if h <= 0.0 {
            (1.0 + h * 12.0).max(0.0) * 0.35
        } else {
            let wobble = 3.0 * (across * 4.0 + t * 0.6).sin();
            let rays = 0.55 + 0.45 * (across * 21.0 + wobble + t * 1.1 + k * 5.0).sin();
            let drift = 0.75 + 0.25 * (across * 1.7 - t * 0.4 + k).sin();
            (1.0 - h).max(0.0).powf(1.6) * rays * drift
        };
        total += strength;
        let tint = mix(hex(hem), hex(crown), h.clamp(0.0, 1.0));
        color = add(color, mul(tint, strength));
    }
    (mul(color, 1.0 / total.max(1e-4)), (total * 0.85).min(0.72))
}

struct World {
    t: f32,
    light: bool,
    tones: Tones,
    stone: Vec3,
    spin: f32,
    /// The stone grows a little as the house shrinks, to stay legible.
    stone_scale: f32,
    brooms: Option<[Broom; 2]>,
    camera: Vec3,
    forward: Vec3,
    right: Vec3,
    up: Vec3,
    /// Pixels per unit of view-plane tangent, and the pixel the camera points at.
    lens: f32,
    center: (f32, f32),
    /// Progress of the camera move and of the house's move into the card.
    crane: f32,
    settle: f32,
}

impl World {
    fn new(t: f32, canvas: &Canvas, theme: Theme, house: House) -> Self {
        let (width, height) = (canvas.width as f32, canvas.height as f32);
        let stone = stone_at(t);
        let crane = smooth(1.9, 4.3, t);
        let settle = {
            let x = ((t - SETTLE.0) / (SETTLE.1 - SETTLE.0)).clamp(0.0, 1.0);
            x * x * x * (x * (x * 6.0 - 15.0) + 10.0)
        };
        let tracking = add(
            [stone[0] * 0.8, 0.0, stone[2]],
            [-1.75 + 0.3 * t, 1.25 - 0.1 * t, -2.15],
        );
        let camera = add(
            mul(tracking, 1.0 - crane),
            mul([0.0, OVERHEAD, -0.02], crane),
        );
        let target = mul(add(stone, [0.0, 0.42, 0.75]), 1.0 - crane);
        let forward = normalize(sub(target, camera));
        let right = normalize(cross([0.0, 1.0 - crane * 0.98, crane], forward));
        // Zoom in log space so it feels even.
        let fit = height.min(width * 0.62);
        let overhead = |radius: f32| (radius * OVERHEAD / HOUSE_RADIUS).ln();
        let wide = lerp((fit * 0.95).ln(), overhead(fit * 0.43), crane);
        Self {
            t,
            light: theme.light,
            tones: tones(theme),
            stone,
            spin: 0.5 + 5.2 * (1.0 - (1.0 - (t / REST).min(1.0)).powf(1.7)),
            stone_scale: 1.0 + settle * (0.7 - house.radius / 50.0).clamp(0.0, 0.3),
            brooms: (t < REST).then(|| [broom(0, t), broom(1, t)]),
            camera,
            forward,
            right,
            up: cross(forward, right),
            lens: lerp(wide, overhead(house.radius), settle).exp(),
            center: (
                lerp(width / 2.0, house.x, settle),
                lerp(height / 2.0, house.y, settle),
            ),
            crane,
            settle,
        }
    }

    /// Distance to the nearest prop and what it is made of.
    fn nearest(&self, p: Vec3) -> (f32, Material) {
        let local = sub(p, self.stone);
        let gap = local[0].hypot(local[2]) - STONE_RADIUS * self.stone_scale;
        let mut best = if gap > 0.45 {
            (gap - 0.05, Material::Granite)
        } else {
            let (body, handle) = stone(self.stone_space(p));
            if handle < body {
                (handle * self.stone_scale, Material::Handle)
            } else {
                (body * self.stone_scale, Material::Granite)
            }
        };
        for (i, broom) in self.brooms.iter().flatten().enumerate() {
            let pad = turn(sub(p, add(broom.head, [0.0, 0.07, 0.0])), broom.angle);
            let pad = rounded_box(pad, [0.33, 0.06, 0.11], 0.035);
            if pad < best.0 {
                best = (pad, Material::Pad);
            }
            let shaft = capsule(p, add(broom.head, [0.0, 0.1, 0.0]), broom.top, 0.036);
            if shaft < best.0 {
                best = (shaft, Material::Shaft(i));
            }
        }
        best
    }
    fn stone_space(&self, p: Vec3) -> Vec3 {
        mul(turn(sub(p, self.stone), self.spin), 1.0 / self.stone_scale)
    }
    /// The first prop along a ray, if any is closer than `far`.
    fn hit(&self, origin: Vec3, d: Vec3, far: f32) -> Option<(Vec3, Material)> {
        let mut travelled = 0.02;
        for _ in 0..60 {
            let p = add(origin, mul(d, travelled));
            let (distance, material) = self.nearest(p);
            if distance < 0.005 {
                return Some((p, material));
            }
            travelled += distance * 0.95;
            if travelled > far || (p[1] > 2.0 && d[1] > 0.0) {
                return None;
            }
        }
        None
    }
    fn shade(&self, p: Vec3, material: Material, d: Vec3) -> Rgb {
        let e = 0.005;
        let normal = normalize(std::array::from_fn(|i| {
            let (mut a, mut b) = (p, p);
            a[i] += e;
            b[i] -= e;
            self.nearest(a).0 - self.nearest(b).0
        }));
        let base = match material {
            Material::Granite => {
                let q = self.stone_space(p);
                let [x, y, z] = q.map(|v| (v * 38.0) as i32);
                let band = (q[1] - STONE_HALF_HEIGHT).abs() < 0.04;
                let grain = if band {
                    0.95
                } else {
                    0.53 + 0.26 * noise(x + 97 * y, z)
                };
                [grain * 0.78, grain * 0.86, grain]
            }
            Material::Handle => hex(0xffc247),
            Material::Pad => hex(0xffe3a0),
            Material::Shaft(0) => hex(0xff5d68),
            Material::Shaft(_) => hex(0x35d0c3),
        };
        let sun = normalize([-0.55, 0.85, -0.35]);
        let diffuse = dot(normal, sun).max(0.0) * 0.78 + 0.24 + 0.16 * normal[1].max(0.0);
        let half = normalize(sub(sun, d));
        let specular = dot(normal, half).max(0.0).powi(48) * 0.95;
        let rim = (1.0 + dot(normal, d)).clamp(0.0, 1.0).powi(3) * 0.35;
        add(
            add(mul(base, diffuse), [specular; 3]),
            mul([0.35, 0.65, 1.0], rim),
        )
    }

    /// Color and coverage of the ice at `p`, seen from `distance` along `d`.
    fn ice(&self, p: Vec3, distance: f32, d: Vec3) -> (Rgb, f32) {
        let tones = &self.tones;
        let (x, z) = (p[0], p[2]);
        let r = x.hypot(z);
        let in_house = r < HOUSE_RADIUS;
        // Width over which edges blend, growing with distance.
        let soft = 0.0035 * distance / (self.lens / 100.0).clamp(0.3, 1.0);

        let mut c = tones.ice;
        let pool = (-((x - 0.6) * 0.8).powi(2)).exp() * smooth(16.0, 3.0, (z + 2.0).abs());
        c = mix(c, tones.glow, 0.55 * pool * (1.0 - 0.6 * self.crane));
        for (radius, color) in [
            (HOUSE_RADIUS, tones.blue),
            (1.22, tones.white),
            (0.61, tones.red),
            (0.18, tones.white),
        ] {
            c = mix(c, color, smooth(radius + soft, radius - soft, r));
        }
        let line = |v: f32| smooth(0.022 + soft, 0.004, v.abs());
        let hog = line(z + 6.4) * 1.6;
        let lines = line(x).max(line(z)).max(line(z - HOUSE_RADIUS)).max(hog);
        let fade = if in_house {
            0.5 * (1.0 - self.settle)
        } else {
            1.0
        };
        c = mix(c, tones.line, (0.5 * lines).min(1.0) * fade);

        // Pebble: frozen droplets that the brooms polish flat behind them.
        let (gx, gz) = (x * 9.0, z * 9.0);
        let seed = noise(gx.floor() as i32, gz.floor() as i32);
        let (fx, fz) = (gx.fract().abs() - 0.5, gz.fract().abs() - 0.5);
        let droplet =
            smooth(0.36, 0.12, (fx - (seed - 0.5) * 0.5).hypot(fz)) * smooth(13.0, 4.0, distance);
        let twinkle = 0.5 + 0.5 * (self.t * 2.0 + seed * 40.0).sin();
        let front = self.stone[2] + 0.8;
        let swept = smooth(0.50, 0.36, (x - path(z)).abs())
            * smooth(front, front - 0.25, z)
            * (1.0 - 0.85 * smooth(REST - 0.2, REST + 0.5, self.t));
        // A ripple runs out through the pebble when the stone stops.
        let age = self.t - REST;
        let ripple = if age > 0.0 {
            (-((r - age * 3.4) / 0.28).powi(2)).exp() * smooth(1.3, 0.2, age)
        } else {
            0.0
        };
        let sparkle = 0.07 + 0.30 * seed * seed * twinkle + ripple * 0.6;
        let pebble = droplet * sparkle * (1.0 - swept) * (1.0 - 0.75 * self.settle);
        c = add(c, mul(tones.pebble, pebble));
        c = add(c, mul([0.30, 0.42, 0.55], ripple * 0.45));
        c = mix(c, tones.glow, swept * if in_house { 0.12 } else { 0.42 });
        if !self.light {
            let (color, strength) = aurora([d[0], -d[1], d[2]], self.t);
            let fresnel = (1.0 + d[1]).clamp(0.0, 1.0).powi(4);
            let gloss = fresnel * (0.30 + 0.45 * swept) * (1.0 - self.crane);
            c = add(c, mul(color, strength * gloss));
        }

        // 1 at the sides and back of the sheet.
        let edge = (x.abs() / 2.55).max((z - 0.35) / 3.3);
        let rail = smooth(0.014 + soft * 0.4, 0.0, (edge - 0.985).abs());
        c = mix(c, tones.line, rail * 0.8);
        let far = mul(tones.ice, if self.light { 1.0 } else { 0.75 });
        let haze = if in_house { 0.25 } else { 0.8 };
        c = mix(c, far, smooth(7.0, 15.0, distance) * haze);

        // Frost races outward from the camera, ragged crystals first.
        let crystal = noise((x * 8.0) as i32, (z * 8.0) as i32 + 500) - 0.5;
        let frozen = self.t * self.t * 9.0 + self.t * 7.0 - distance + 1.5 * crystal;
        c = mix(c, tones.frost, smooth(1.6, 0.0, frozen) * 0.75);
        let frost = smooth(0.0, 0.5, frozen);
        if in_house {
            return (c, if frozen > 0.25 { 1.0 } else { frost });
        }
        if self.settle == 0.0 {
            return (c, if edge < 1.0 { frost } else { 0.0 });
        }
        // The sheet closes in on the house like an iris while the card takes over.
        let iris = HOUSE_RADIUS + 4.0 * (1.0 - smooth(0.0, 0.4, self.settle));
        c = mix(c, tones.frost, smooth(iris - 0.35, iris, r) * 0.8);
        (c, if edge < 1.0 && r < iris { 1.0 } else { 0.0 })
    }

    fn pixel(&self, x: f32, y: f32) -> (Rgb, f32) {
        let across = mul(self.right, (x - self.center.0) / self.lens);
        let upward = mul(self.up, (self.center.1 - y) / self.lens);
        let d = normalize(add(self.forward, add(across, upward)));
        let down = d[1] < -0.001;
        let far = if down { -self.camera[1] / d[1] } else { 30.0 };
        let ground = add(self.camera, mul(d, far));
        if down && self.settle >= 1.0 && ground[0].hypot(ground[2]) > HOUSE_RADIUS + 0.05 {
            return ([0.0; 3], 0.0);
        }
        if let Some((p, material)) = self.hit(self.camera, d, far) {
            return (self.shade(p, material, d), 1.0);
        }
        if !down {
            if self.light {
                return ([0.0; 3], 0.0);
            }
            let (color, coverage) = aurora(d, self.t);
            let fade = smooth(0.0, 1.2, self.t) * (1.0 - self.crane).powi(2);
            return (color, coverage * fade);
        }
        let (mut c, coverage) = self.ice(ground, far, d);
        if coverage <= 0.0 {
            return (c, 0.0);
        }
        let clearance = self.nearest([ground[0], 0.03, ground[2]]).0;
        let shadow = smooth(0.0, 0.28 - 0.12 * self.settle, clearance);
        c = mul(c, 0.42 + 0.58 * shadow);
        if length(sub(ground, self.stone)) < 2.6 {
            let up = [d[0], -d[1], d[2]];
            if let Some((p, material)) = self.hit(ground, up, 2.5) {
                let strength = 0.42 * smooth(1.1, 0.0, p[1]);
                c = mix(c, self.shade(p, material, up), strength);
            }
        }
        (c, coverage)
    }
    /// Four samples per pixel. A pixel more than half under a solid shape counts as solid,
    /// so silhouettes stay crisp instead of dithering.
    fn smooth_pixel(&self, x: f32, y: f32) -> (Rgb, f32) {
        let (mut color, mut coverage, mut solid) = ([0.0; 3], 0.0, 0);
        for (dx, dy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
            let (c, a) = self.pixel(x + dx, y + dy);
            color = add(color, mul(c, a));
            coverage += a;
            solid += u8::from(a >= 1.0);
        }
        let color = mul(color, 1.0 / coverage.max(1e-4));
        match solid {
            0 => (color, coverage / 4.0),
            1 => (color, 0.0),
            _ => (color, 1.0),
        }
    }
    fn project(&self, p: Vec3) -> Option<(f32, f32)> {
        let v = sub(p, self.camera);
        let depth = dot(v, self.forward);
        (depth > 0.2).then(|| {
            let scale = self.lens / depth;
            (
                self.center.0 + dot(v, self.right) * scale,
                self.center.1 - dot(v, self.up) * scale,
            )
        })
    }
}

/// Ice dust thrown sideways by the broom pads.
fn dust(canvas: &mut Canvas, world: &World) {
    const RATE: f32 = 260.0;
    const LIFE: f32 = 0.75;
    let first = ((world.t - LIFE).max(0.0) * RATE) as i32 + 1;
    for k in first..=(world.t * RATE) as i32 {
        let born = k as f32 / RATE;
        let age = world.t - born;
        let (kick, lift, spread) = (noise(k, 7), noise(k, 13), noise(k, 29));
        let life = 0.25 + 0.5 * spread;
        if age > life || effort(born) < 0.6 {
            continue;
        }
        let i = k as usize % 2;
        let side = stroke(i, born).cos().signum();
        let head = broom(i, born).head;
        let p = [
            head[0] + side * (0.3 + age * (0.5 + 1.6 * kick)),
            0.04 + age * (0.5 + 1.5 * lift) - 2.3 * age * age,
            head[2] + (spread - 0.3) * 0.3 + age * 1.8 * kick,
        ];
        let Some((x, y)) = world.project(p).filter(|_| p[1] >= 0.0) else {
            continue;
        };
        if x < 0.0 || y < 0.0 || x as usize >= canvas.width || y as usize >= canvas.height {
            continue;
        }
        let pixel = &mut canvas.pixels[y as usize * canvas.width + x as usize];
        let strength = (1.0 - age / life) * 0.95;
        pixel.0 = mix(pixel.0, world.tones.dust, strength);
        pixel.1 = pixel.1.max(strength);
    }
}

pub(super) fn draw(canvas: &mut Canvas, t: f32, theme: Theme, house: House) {
    let world = World::new(t, canvas, theme, house);
    let width = canvas.width;
    // Every pixel is independent; threads take short bands so the busy middle is shared.
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(8));
    let band = canvas.height.div_ceil(threads * 4).max(1);
    let bands = std::sync::Mutex::new(canvas.pixels.chunks_mut(band * width).enumerate());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let next = bands.lock().unwrap().next();
                    let Some((n, pixels)) = next else { break };
                    for (i, pixel) in pixels.iter_mut().enumerate() {
                        let (x, y) = ((i % width) as f32, (n * band + i / width) as f32);
                        *pixel = if world.crane >= 1.0 {
                            world.smooth_pixel(x, y)
                        } else {
                            world.pixel(x + 0.5, y + 0.5)
                        };
                    }
                }
            });
        }
    });
    dust(canvas, &world);
}
