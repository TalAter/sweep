//! Vectors, noise, and the signed distance fields of the curling props. World units are
//! meters; the ice is the plane `y = 0` and the sheet runs along `z`.

pub(super) type Vec3 = [f32; 3];

pub(super) fn add(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|i| a[i] + b[i])
}
pub(super) fn sub(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|i| a[i] - b[i])
}
pub(super) fn mul(a: Vec3, s: f32) -> Vec3 {
    a.map(|x| x * s)
}
pub(super) fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub(super) fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
pub(super) fn length(a: Vec3) -> f32 {
    dot(a, a).sqrt()
}
pub(super) fn normalize(a: Vec3) -> Vec3 {
    mul(a, 1.0 / length(a).max(1e-6))
}
/// Rotation about the vertical axis.
pub(super) fn turn(p: Vec3, angle: f32) -> Vec3 {
    let (s, c) = angle.sin_cos();
    [c * p[0] - s * p[2], p[1], s * p[0] + c * p[2]]
}
pub(super) fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
/// Smoothstep from 0 at `a` to 1 at `b`; `a` may be the larger one.
pub(super) fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// A stable pseudo-random value in `0..=1` for a lattice point.
pub(super) fn noise(x: i32, y: i32) -> f32 {
    let mut h = (x as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((y as u32).wrapping_mul(668_265_263));
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 0xffff) as f32 / 65535.0
}

pub(super) fn capsule(p: Vec3, a: Vec3, b: Vec3, radius: f32) -> f32 {
    let (pa, ba) = (sub(p, a), sub(b, a));
    let h = (dot(pa, ba) / dot(ba, ba)).clamp(0.0, 1.0);
    length(sub(pa, mul(ba, h))) - radius
}
pub(super) fn rounded_box(p: Vec3, half: Vec3, radius: f32) -> f32 {
    let q: Vec3 = std::array::from_fn(|i| p[i].abs() - half[i] + radius);
    length(q.map(|v| v.max(0.0))) + q[0].max(q[1]).max(q[2]).min(0.0) - radius
}

/// Stone dimensions, oversized against the house so it reads in a few cells.
pub(super) const STONE_RADIUS: f32 = 0.36;
pub(super) const STONE_HALF_HEIGHT: f32 = 0.15;

/// Distances to a stone resting at the origin: its granite body and its handle.
pub(super) fn stone(p: Vec3) -> (f32, f32) {
    let top = 2.0 * STONE_HALF_HEIGHT;
    let round = STONE_HALF_HEIGHT * 0.8;
    let from_axis = p[0].hypot(p[2]);
    let dx = from_axis - (STONE_RADIUS - round);
    let dy = (p[1] - STONE_HALF_HEIGHT).abs() - STONE_HALF_HEIGHT * 0.15;
    let body = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - round;
    let cap = (from_axis - 0.13).max((p[1] - top).abs() - 0.02);
    let grip = capsule(p, [-0.13, top + 0.10, 0.0], [0.15, top + 0.12, 0.0], 0.04);
    let neck = capsule(p, [-0.13, top + 0.10, 0.0], [-0.09, top, 0.0], 0.045);
    (body, cap.min(grip).min(neck))
}
