//! A small picture that shapes with soft edges are painted on.

use countlet_core::garden::V;
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

pub type Rgb = [f32; 3];

pub fn mix(a: Rgb, b: Rgb, part: f32) -> Rgb {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * part)
}

/// A finished drawing in several sizes, so that a small one is as smooth as a large one.
pub struct Sprite {
    levels: Vec<(usize, Vec<[f32; 4]>)>,
    /// Where its stalk is, and how long it is, as parts of its width.
    pub root: (f32, f32),
    pub reach: f32,
}

impl Sprite {
    /// From a square drawing with `n` pixels on each side, whose colours are already multiplied by how solid they are.
    pub fn new(n: usize, pixels: Vec<[f32; 4]>, root: (f32, f32), reach: f32) -> Sprite {
        let mut levels = vec![(n, pixels)];
        while let Some((n, last)) = levels.last().filter(|(n, _)| *n > 12) {
            let half = n / 2;
            let at = |x: usize, y: usize| last[y * n + x];
            let small = (0..half * half).map(|i| {
                let (x, y) = (i % half * 2, i / half * 2);
                let four = [at(x, y), at(x + 1, y), at(x, y + 1), at(x + 1, y + 1)];
                std::array::from_fn(|c| four.iter().map(|p| p[c]).sum::<f32>() / 4.0)
            });
            let next = (half, small.collect());
            levels.push(next);
        }
        Sprite { levels, root, reach }
    }
}

/// How a sprite is put on the canvas.
#[derive(Clone, Copy)]
pub struct Stamp {
    pub at: V,
    pub angle: f32,
    pub length: f32,
    /// How much of its length and width can be seen, as it is turned away.
    pub long: f32,
    pub wide: f32,
    pub light: f32,
    pub alpha: f32,
    /// Leaves with different numbers turn at different times and into other colours. Below 0 nothing turns.
    pub kin: f32,
}

pub struct Canvas {
    pub w: usize,
    pub h: usize,
    /// Screen pixels in one of the units that everything is given in, and the place of the top left corner.
    scale: f32,
    origin: V,
    /// From 0 in summer to 1 in autumn.
    pub autumn: f32,
    pixels: Vec<[f32; 4]>,
}

impl Canvas {
    pub fn new(origin: V, size: V, scale: f32) -> Canvas {
        let (w, h) = ((size.x * scale).ceil().max(1.0) as usize, (size.y * scale).ceil().max(1.0) as usize);
        Canvas { w, h, scale, origin, autumn: 0.0, pixels: vec![[0.0; 4]; w * h] }
    }

    fn to(&self, p: V) -> (f32, f32) {
        ((p.x - self.origin.x) * self.scale, (p.y - self.origin.y) * self.scale)
    }

    pub fn place_of(&self, x: usize, y: usize) -> V {
        V { x: self.origin.x + (x as f32 + 0.5) / self.scale, y: self.origin.y + (y as f32 + 0.5) / self.scale }
    }

    /// Asks `f` for each pixel in this box how solid it is and in which colour.
    fn fill(&mut self, (x0, y0, x1, y1): (f32, f32, f32, f32), f: impl Fn(f32, f32) -> Option<([f32; 3], f32)>) {
        let clip = |a: f32, most: usize| a.clamp(0.0, most as f32) as usize;
        let (left, right) = (clip(x0.floor(), self.w), clip(x1.ceil(), self.w));
        for y in clip(y0.floor(), self.h)..clip(y1.ceil(), self.h) {
            let row = y * self.w;
            for x in left..right {
                if let Some((c, a)) = f(x as f32 + 0.5, y as f32 + 0.5) {
                    blend(&mut self.pixels[row + x], c.map(|c| c * a), a);
                }
            }
        }
    }

    /// Sets each pixel to what `f` says, colours multiplied already.
    pub fn each(&mut self, f: impl Fn(V, [f32; 4]) -> [f32; 4]) {
        for y in 0..self.h {
            for x in 0..self.w {
                let p = self.place_of(x, y);
                let i = y * self.w + x;
                self.pixels[i] = f(p, self.pixels[i]);
            }
        }
    }

    pub fn stamp(&mut self, s: &Sprite, how: Stamp) {
        let long = how.length * self.scale;
        if long < 1.0 || how.alpha <= 0.0 {
            return;
        }
        // The smallest drawing that still has a pixel for each on the screen.
        let (n, pixels) = s.levels.iter().rev().find(|(n, _)| *n as f32 * s.reach >= long).unwrap_or(&s.levels[0]);
        let unit = long / s.reach;
        let (px, py) = self.to(how.at);
        let (sin, cos) = how.angle.sin_cos();
        let wide = if how.wide.abs() < 0.14 { 0.14_f32.copysign(how.wide) } else { how.wide };
        let (kx, ky) = (1.0 / (unit * how.long.max(0.2)), 1.0 / (unit * wide));
        let far = long * 1.12;
        let (turned, dye) = if how.kin < 0.0 { (0.0, [0.0; 3]) } else { dyed(how.kin, self.autumn) };
        let n = *n;
        self.fill((px - far, py - far, px + far, py + far), |x, y| {
            let (dx, dy) = (x - px, y - py);
            let u = (s.root.0 + (cos * dx + sin * dy) * kx) * n as f32 - 0.5;
            let v = (s.root.1 + (cos * dy - sin * dx) * ky) * n as f32 - 0.5;
            if u < 0.0 || v < 0.0 || u >= (n - 1) as f32 || v >= (n - 1) as f32 {
                return None;
            }
            let (i, j) = (u as usize, v as usize);
            let (fu, fv) = (u - i as f32, v - j as f32);
            let at = |i: usize, j: usize| &pixels[j * n + i];
            let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1));
            let p: [f32; 4] = std::array::from_fn(|k| (a[k] * (1.0 - fu) + b[k] * fu) * (1.0 - fv) + (c[k] * (1.0 - fu) + d[k] * fu) * fv);
            (p[3] > 0.004).then(|| {
                let c = [p[0], p[1], p[2]].map(|c| c / p[3]);
                // Its light and its veins stay as they are.
                let bright = 0.3 * c[0] + 0.6 * c[1] + 0.1 * c[2];
                let c = mix(c, dye.map(|d| d * bright * 1.75), turned);
                (c.map(|c| (c * how.light).min(1.0)), p[3] * how.alpha)
            })
        });
    }

    /// A round piece of a stem or a body, lit from above on the left.
    pub fn rod(&mut self, a: V, b: V, (ra, rb): (f32, f32), (dark, light): (Rgb, Rgb), alpha: f32) {
        let ((ax, ay), (bx, by)) = (self.to(a), self.to(b));
        let (ra, rb) = ((ra * self.scale).max(0.35), (rb * self.scale).max(0.35));
        let (dx, dy) = (bx - ax, by - ay);
        let all = (dx * dx + dy * dy).max(1e-6);
        let r = ra.max(rb) + 1.0;
        self.fill((ax.min(bx) - r, ay.min(by) - r, ax.max(bx) + r, ay.max(by) + r), |x, y| {
            let t = (((x - ax) * dx + (y - ay) * dy) / all).clamp(0.0, 1.0);
            let (ox, oy) = (x - ax - dx * t, y - ay - dy * t);
            let r = ra + (rb - ra) * t;
            let cover = (r - ox.hypot(oy) + 0.5).clamp(0.0, 1.0);
            (cover > 0.0).then(|| {
                let lit = 0.5 - 0.5 * ((ox * 0.5 + oy * 0.86) / r).clamp(-1.0, 1.0);
                (mix(dark, light, lit * lit * (3.0 - 2.0 * lit)), cover * alpha)
            })
        });
    }

    /// A shape without dents, in one colour.
    pub fn plate(&mut self, corners: &[V], colour: Rgb, alpha: f32) {
        let p: Vec<_> = corners.iter().map(|c| self.to(*c)).collect();
        let turn: f32 = (0..p.len()).map(|i| { let (a, b) = (p[i], p[(i + 1) % p.len()]); a.0 * b.1 - b.0 * a.1 }).sum();
        let edges: Vec<_> = (0..p.len())
            .map(|i| {
                let (a, b) = (p[i], p[(i + 1) % p.len()]);
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let k = turn.signum() / dx.hypot(dy).max(1e-6);
                (a, -dy * k, dx * k)
            })
            .collect();
        let edge = |f: fn(f32, f32) -> f32, start: f32, pick: fn(&(f32, f32)) -> f32| p.iter().map(pick).fold(start, f);
        let area = (edge(f32::min, f32::MAX, |p| p.0) - 1.0, edge(f32::min, f32::MAX, |p| p.1) - 1.0, edge(f32::max, 0.0, |p| p.0) + 1.0, edge(f32::max, 0.0, |p| p.1) + 1.0);
        self.fill(area, |x, y| {
            let inside = edges.iter().map(|(a, nx, ny)| (x - a.0) * nx + (y - a.1) * ny).fold(f32::MAX, f32::min);
            let cover = (inside + 0.5).clamp(0.0, 1.0);
            (cover > 0.0).then_some((colour, cover * alpha))
        });
    }

    /// Clear inside, with a bright rim and a light spot.
    pub fn bubble(&mut self, at: V, radius: f32, alpha: f32) {
        let ((x0, y0), r) = (self.to(at), (radius * self.scale).max(0.8));
        self.fill((x0 - r - 1.0, y0 - r - 1.0, x0 + r + 1.0, y0 + r + 1.0), |x, y| {
            let (dx, dy) = ((x - x0) / r, (y - y0) / r);
            let d = dx.hypot(dy);
            let cover = ((1.0 - d) * r + 0.5).clamp(0.0, 1.0);
            let spot = (-((dx + 0.4) / 0.24).powi(2) - ((dy + 0.44) / 0.2).powi(2)).exp();
            let a = (0.06 + 0.5 * d.min(1.0).powi(5) + 0.9 * spot).min(1.0) * cover * alpha;
            (a > 0.004).then_some(([0.82, 0.95, 1.0], a))
        });
    }

    /// A flat ring on the water, seen from the side.
    pub fn ring(&mut self, at: V, radius: f32, alpha: f32) {
        let ((x0, y0), r) = (self.to(at), radius * self.scale);
        let high = (r * 0.3).max(1.0);
        self.fill((x0 - r - 2.0, y0 - high - 2.0, x0 + r + 2.0, y0 + high + 2.0), |x, y| {
            let d = ((x - x0) / r).hypot((y - y0) / high);
            let a = (1.0 - (d - 1.0).abs() * high * 0.9).clamp(0.0, 1.0) * alpha;
            (a > 0.004).then_some(([0.8, 0.94, 0.97], a))
        });
    }

    /// Puts another canvas of the same size over this one.
    pub fn under(&mut self, over: &Canvas) {
        for (u, o) in self.pixels.iter_mut().zip(&over.pixels) {
            blend(u, [o[0], o[1], o[2]], o[3]);
        }
    }

    /// Softens everything, as if it were further away.
    pub fn soften(&mut self, radius: f32) {
        let r = (radius * self.scale).round() as usize;
        if r == 0 {
            return;
        }
        for _ in 0..2 {
            smear(&mut self.pixels, self.w, r, false);
            smear(&mut self.pixels, self.w, r, true);
        }
    }

    pub fn image(&self) -> Image {
        let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(self.w as u32, self.h as u32);
        for (to, p) in buffer.make_mut_slice().iter_mut().zip(&self.pixels) {
            let [r, g, b, a] = p.map(|c| (c * 255.0 + 0.5) as u8);
            *to = Rgba8Pixel { r: r.min(a), g: g.min(a), b: b.min(a), a };
        }
        Image::from_rgba8_premultiplied(buffer)
    }
}

/// How far such a leaf has turned, and into which colour.
fn dyed(kin: f32, autumn: f32) -> (f32, Rgb) {
    const DYES: [Rgb; 6] = [[1.0, 0.72, 0.16], [1.0, 0.50, 0.12], [0.86, 0.30, 0.12], [1.0, 0.82, 0.30], [0.72, 0.20, 0.13], [0.86, 0.66, 0.20]];
    let part = (kin * 0.618).fract();
    (countlet_core::garden::ease(autumn * 1.9 - part * 0.9) * 0.94, DYES[((kin * 3.77).fract() * 6.0) as usize % 6])
}

fn blend(under: &mut [f32; 4], over: Rgb, a: f32) {
    for (u, o) in under.iter_mut().zip([over[0], over[1], over[2], a]) {
        *u = *u * (1.0 - a) + o;
    }
}

/// The middle of the neighbours in a row or in a column.
fn smear(pixels: &mut [[f32; 4]], w: usize, r: usize, down: bool) {
    let h = pixels.len() / w;
    let (lines, long) = if down { (w, h) } else { (h, w) };
    let index = |line: usize, i: usize| if down { i * w + line } else { line * w + i };
    let mut old = vec![[0.0_f32; 4]; long];
    for line in 0..lines {
        for (i, o) in old.iter_mut().enumerate() {
            *o = pixels[index(line, i)];
        }
        let at = |i: isize| old[i.clamp(0, long as isize - 1) as usize];
        let mut sum = [0.0_f32; 4];
        for i in -(r as isize)..=r as isize {
            sum = std::array::from_fn(|c| sum[c] + at(i)[c]);
        }
        for i in 0..long as isize {
            pixels[index(line, i as usize)] = sum.map(|s| (s / (2 * r + 1) as f32).max(0.0));
            let (new, gone) = (at(i + r as isize + 1), at(i - r as isize));
            sum = std::array::from_fn(|c| sum[c] + new[c] - gone[c]);
        }
    }
}
