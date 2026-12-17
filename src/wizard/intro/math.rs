//! Small numeric helpers shared by the intro's drawing code.

pub(super) type Point = [f32; 2];

pub(super) fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
/// Smoothstep from 0 at `a` to 1 at `b`; `a` may be the larger one.
pub(super) fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// `x` in `count` even steps per unit. A slow fade in steps leaves most cells unchanged from
/// one frame to the next, which keeps the intro light enough for a remote terminal.
pub(super) fn steps(x: f32, count: f32) -> f32 {
    (x * count).round() / count
}
/// A stable pseudo-random value in `0..=1` for a lattice point.
pub(super) fn noise(x: i32, y: i32) -> f32 {
    let mut h = (x as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((y as u32).wrapping_mul(668_265_263));
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 0xffff) as f32 / 65535.0
}
/// Distance to a rounded box centered at the origin.
pub(super) fn rounded_box([x, y]: Point, half: Point, radius: f32) -> f32 {
    let (qx, qy) = (x.abs() - half[0] + radius, y.abs() - half[1] + radius);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius
}
/// Position along the segment `a`–`b` (0–1), signed offset from its line, and distance.
pub(super) fn segment(p: Point, a: Point, b: Point) -> (f32, f32, f32) {
    let (bx, by) = (b[0] - a[0], b[1] - a[1]);
    let (px, py) = (p[0] - a[0], p[1] - a[1]);
    let length = bx.hypot(by);
    let along = ((px * bx + py * by) / (length * length)).clamp(0.0, 1.0);
    let offset = (px * by - py * bx) / length;
    (along, offset, (px - bx * along).hypot(py - by * along))
}
