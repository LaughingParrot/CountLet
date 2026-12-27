//! The leaves and blossoms, calculated once when they are needed: an outline, a curved surface with veins, and light on it.

use super::canvas::{mix, Rgb, Sprite};
use countlet_core::garden::{Chance, Kind};

/// Pixels on each side of a drawing.
const N: usize = 72;
/// The length of a leaf, and where its stalk is.
const REACH: f32 = 0.8;
const ROOT: (f32, f32) = (0.14, 0.5);
/// Of each kind: three full grown and two young ones.
const AGES: [f32; 5] = [0.0, 0.1, 0.2, 0.55, 0.85];
const LIGHT: [f32; 3] = [-0.42, -0.62, 0.66];

type P = (f32, f32);

pub struct Leaves {
    kinds: [Vec<Sprite>; 3],
    pub blossoms: Vec<Sprite>,
}

impl Leaves {
    pub fn draw() -> Leaves {
        let of = |k: Kind| AGES.iter().enumerate().map(|(i, young)| leaf(k, i as u32 + 1, *young)).collect();
        Leaves { kinds: [Kind::Heart, Kind::Ivy, Kind::Herb].map(of), blossoms: (0..2).map(blossom).collect() }
    }

    pub fn get(&self, kind: Kind, pick: usize) -> &Sprite {
        let all = &self.kinds[kind as usize];
        &all[pick % all.len()]
    }
}

/// One side of a leaf from the stalk at (0, 0) to the tip at (1, 0).
fn half(kind: Kind) -> &'static [P] {
    match kind {
        Kind::Heart => &[(0.10, 0.0), (0.02, 0.10), (-0.05, 0.22), (-0.02, 0.35), (0.09, 0.43), (0.25, 0.445), (0.42, 0.39), (0.58, 0.29), (0.73, 0.18), (0.86, 0.08), (1.0, 0.0)],
        Kind::Ivy => &[(0.12, 0.0), (0.03, 0.08), (-0.06, 0.17), (-0.09, 0.30), (-0.01, 0.36), (0.08, 0.36), (0.16, 0.39), (0.22, 0.50), (0.30, 0.58), (0.38, 0.54), (0.43, 0.42), (0.49, 0.30), (0.58, 0.235), (0.72, 0.17), (0.87, 0.08), (1.0, 0.0)],
        Kind::Herb => &[(0.0, 0.0), (0.08, 0.06), (0.2, 0.15), (0.36, 0.215), (0.52, 0.21), (0.68, 0.155), (0.84, 0.07), (1.0, 0.0)],
    }
}

/// From where to where they go, and how strong they are.
fn veins(kind: Kind) -> Vec<(P, P, f32)> {
    let mut all = vec![((0.05, 0.0), (1.0, 0.0), 1.0)];
    for k in [1.0_f32, -1.0] {
        let mut side = |t: f32, x: f32, y: f32| all.push(((t, 0.0), (x, k * y), 0.6));
        match kind {
            Kind::Heart => {
                side(0.08, 0.02, 0.33);
                [0.11, 0.25, 0.39, 0.54, 0.69, 0.82].iter().enumerate().for_each(|(i, t)| {
                    let left = 1.02 - i as f32 * 0.16;
                    side(*t, t + 0.2 * left, 0.42 * left);
                });
            }
            Kind::Ivy => {
                [(0.41, 0.137), (0.53, 0.114), (0.66, 0.09), (0.78, 0.066)].into_iter().for_each(|(t, y)| side(t, t + 0.09, y));
                all.push(((0.1, 0.0), (0.30, k * 0.56), 0.9));
                all.push(((0.1, 0.0), (-0.06, k * 0.31), 0.9));
                all.push(((0.19, k * 0.26), (0.32, k * 0.30), 0.5));
                all.push(((0.19, k * 0.26), (0.13, k * 0.36), 0.5));
            }
            Kind::Herb => [0.12_f32, 0.24, 0.36, 0.48, 0.6, 0.72, 0.84].into_iter().for_each(|t| side(t, t + 0.14, 0.17 * (1.1 - (t - 0.35).abs()))),
        }
    }
    all
}

/// A smooth line through these points.
fn smooth(p: &[P]) -> Vec<P> {
    let at = |i: isize| p[i.clamp(0, p.len() as isize - 1) as usize];
    let mut out = Vec::new();
    for i in 0..p.len() as isize - 1 {
        let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        for t in [0.0_f32, 0.25, 0.5, 0.75] {
            let one = |a: f32, b: f32, c: f32, d: f32| 0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (3.0 * b - a - 3.0 * c + d) * t * t * t);
            out.push((one(a.0, b.0, c.0, d.0), one(a.1, b.1, c.1, d.1)));
        }
    }
    out.push(p[p.len() - 1]);
    out
}

/// How far it is to this line, and at which part of it.
fn far((x, y): P, a: P, b: P) -> (f32, f32) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy).max(1e-9)).clamp(0.0, 1.0);
    ((x - a.0 - t * dx).hypot(y - a.1 - t * dy), t)
}

/// Soft spots, from 0 to 1.
fn spots(c: &mut Chance, cell: usize) -> Vec<f32> {
    let n = N / cell + 2;
    let grid: Vec<f32> = (0..n * n).map(|_| c.part()).collect();
    let soft = |t: f32| t * t * (3.0 - 2.0 * t);
    let all = (0..N * N).map(|i| {
        let (x, y) = ((i % N) as f32 / cell as f32, (i / N) as f32 / cell as f32);
        let (a, b, u, v) = (x as usize, y as usize, soft(x.fract()), soft(y.fract()));
        let g = |a: usize, b: usize| grid[b * n + a];
        (g(a, b) * (1.0 - u) + g(a + 1, b) * u) * (1.0 - v) + (g(a, b + 1) * (1.0 - u) + g(a + 1, b + 1) * u) * v
    });
    all.collect()
}

fn bell(d: f32, wide: f32) -> f32 {
    (-(d / wide).powi(2)).exp()
}

/// The place of each pixel as seen from the stalk.
fn place(i: usize) -> P {
    (((i % N) as f32 + 0.5) / N as f32, ((i / N) as f32 + 0.5) / N as f32)
}

fn leaf(kind: Kind, seed: u32, young: f32) -> Sprite {
    const FLAT: f32 = 0.86;
    let mut chance = Chance::new(seed * 31 + kind as u32);
    let one = smooth(half(kind));
    let edge: Vec<P> = one.iter().copied().chain(one.iter().rev().map(|(x, y)| (*x, -y))).collect();
    let veins = veins(kind);
    let at = |i: usize| {
        let (x, y) = place(i);
        ((x - ROOT.0) / REACH, (y - ROOT.1) / REACH / FLAT)
    };
    // How far inside each pixel is, how near a vein, and how high.
    let (mut inside, mut vein, mut near, mut height) = (vec![0.0; N * N], vec![0.0_f32; N * N], vec![9.0_f32; N * N], vec![0.0; N * N]);
    let (rough, fine) = (spots(&mut chance, 9), spots(&mut chance, 4));
    for i in 0..N * N {
        let p = at(i);
        let (mut d, mut odd) = (9.0_f32, false);
        for (k, a) in edge.iter().enumerate() {
            let b = edge[(k + 1) % edge.len()];
            d = d.min(far(p, *a, b).0);
            odd ^= (a.1 > p.1) != (b.1 > p.1) && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0;
        }
        inside[i] = if odd { d } else { -d };
        for (a, b, strong) in &veins {
            let (d, t) = far(p, *a, *b);
            vein[i] = vein[i].max(strong * bell(d, 0.017 * (1.0 - 0.5 * t) * (0.5 + 0.5 * strong)));
            near[i] = near[i].min(d);
        }
        // The blade bulges between the veins, is folded along the middle, and bends down at its tip and edge.
        let rim = (1.0 - inside[i] * 9.0).clamp(0.0, 1.0);
        height[i] = near[i].min(0.09).sqrt() * 0.15 + p.1.abs() * 0.15 - (p.0 - 0.5).max(0.0).powi(2) * 0.35 - p.1 * p.1 * 0.35
            + 0.03 * (p.0 * 15.0 + seed as f32).sin() * rim + (rough[i] - 0.5) * 0.02 + (fine[i] - 0.5) * 0.004;
    }
    let old: Rgb = [[0.075, 0.245, 0.075], [0.095, 0.275, 0.085], [0.06, 0.215, 0.085]][seed as usize % 3];
    let base = mix(old, [0.33, 0.54, 0.14], young);
    let pale: Rgb = [0.46, 0.62, 0.30];
    let steep = |i: usize, step: usize| {
        let (a, b) = (height[i.saturating_sub(step)], height[(i + step).min(N * N - 1)]);
        -(b - a) * 0.5 * N as f32 * REACH
    };
    let pixels = (0..N * N).map(|i| {
        let cover = (inside[i] * REACH * N as f32 + 0.5).clamp(0.0, 1.0);
        if cover == 0.0 {
            return [0.0; 4];
        }
        let (nx, ny) = (steep(i, 1), steep(i, N));
        let nz = 1.0 / (1.0 + nx * nx + ny * ny).sqrt();
        let lit = ((nx * LIGHT[0] + ny * LIGHT[1] + LIGHT[2]) * nz).clamp(0.0, 1.0);
        // Half way between the light and the eye.
        let gloss = ((nx * -0.23 + ny * -0.34 + 0.91) * nz).clamp(0.0, 1.0).powi(22) * 0.10;
        let mut c = base.map(|c| c * (0.80 + 0.42 * (rough[i] * 0.6 + fine[i] * 0.4)));
        c = mix(c, pale, 0.18 * bell(near[i], 0.035));
        c = mix(c, pale, 0.66 * vein[i]);
        let rim = (1.0 - inside[i] * 14.0).clamp(0.0, 1.0);
        let c = c.map(|c| c * (1.0 - 0.16 * rim) * (0.50 + 0.92 * lit) + gloss);
        // Light that shines through on the side away from it.
        let through = (0.12 - (nx * LIGHT[0] + ny * LIGHT[1]) * nz).clamp(0.0, 1.0) * 0.6;
        let c = [c[0] + 0.09 * through, c[1] + 0.16 * through, c[2] + 0.02 * through].map(|c| c.clamp(0.0, 1.0).powf(1.0 / 1.75) * cover);
        [c[0], c[1], c[2], cover]
    });
    Sprite::new(N, pixels.collect(), ROOT, REACH)
}

fn blossom(seed: u32) -> Sprite {
    let pixels = (0..N * N).map(|i| {
        let (x, y) = place(i);
        let (x, y) = ((x - 0.5) / 0.46, (y - 0.5) / 0.46);
        let r = x.hypot(y);
        // From -1 to 1 across each of the five petals.
        let s = (((y.atan2(x) + seed as f32 * 0.4) / std::f32::consts::TAU * 5.0).rem_euclid(1.0) - 0.5) * 2.0;
        let end = 0.98 - 0.42 * s.abs().powf(2.6) - 0.10 * bell(s, 0.12);
        let cover = ((end - r) * 0.46 * N as f32 + 0.5).clamp(0.0, 1.0);
        let shade = (0.82 + 0.18 * (s * 1.4).cos() - 0.18 * bell(1.0 - s.abs(), 0.13) - 0.08 * bell(r, 0.35)) * (1.0 - 0.12 * (x * 0.5 + y * 0.7));
        let c = mix([shade * 0.99, shade * 0.99, shade * 0.95], [0.72, 0.82, 0.44], 0.35 * bell(r - 0.27, 0.09));
        let c = mix(c, [0.95, 0.76, 0.22], (-(r / 0.2).powi(4)).exp()).map(|c| c.clamp(0.0, 1.0) * cover);
        [c[0], c[1], c[2], cover]
    });
    Sprite::new(N, pixels.collect(), (0.5, 0.5), 0.92)
}
