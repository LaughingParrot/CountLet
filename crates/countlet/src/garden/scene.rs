//! What is painted: trees and leaves that stay, climbers that move, animals, and the water.

use super::{
    canvas::{mix, Canvas, Rgb, Stamp},
    leaves::Leaves,
};
use countlet_core::garden::{ease, v, Animal, Chance, Climber, Garden, Kind, Leaf, Litter, Place, SHORE, V};
use std::f32::consts::{PI, TAU};

const BARK: (Rgb, Rgb) = ([0.17, 0.24, 0.09], [0.50, 0.62, 0.29]);
/// Torn plants are behind words that have to be read.
pub const SUNK: f32 = 0.5;
const STALK: (Rgb, Rgb) = ([0.20, 0.32, 0.12], [0.52, 0.66, 0.30]);
/// The same stem in autumn.
const WOOD: (Rgb, Rgb) = ([0.22, 0.15, 0.08], [0.60, 0.46, 0.27]);
const TENDRIL: (Rgb, Rgb) = ([0.32, 0.43, 0.16], [0.62, 0.74, 0.36]);

/// Where the words and buttons of the status area are. Plants behind them are faint.
#[derive(Clone, Copy, PartialEq)]
pub struct Words {
    pub from: V,
    pub to: V,
}

impl Words {
    /// How much of a plant can be seen here.
    pub fn leave(&self, at: V) -> f32 {
        let out = (self.from.x - at.x).max(at.x - self.to.x).max(self.from.y - at.y).max(at.y - self.to.y);
        0.26 + 0.74 * ease(out / 16.0 + 0.5)
    }
}

fn woody(of: (Rgb, Rgb), on: &Canvas) -> (Rgb, Rgb) {
    let part = 0.8 * ease(on.autumn * 1.4 - 0.4);
    (mix(of.0, WOOD.0, part), mix(of.1, WOOD.1, part))
}

fn turned(angle: f32, length: f32) -> V {
    v(angle.cos() * length, angle.sin() * length)
}

fn stamp(at: V, angle: f32, length: f32, alpha: f32) -> Stamp {
    Stamp { at, angle, length, long: 1.0, wide: 1.0, light: 1.0, alpha, kin: -1.0 }
}

// ---- What stays ----

/// The trees and the leaves at the edge. They are painted once.
pub fn backdrop(leaves: &Leaves, width: f32, words: Words, dark: bool, autumn: f32, scale: f32) -> Canvas {
    let size = v(width, SHORE);
    let mut far = Canvas::new(V::default(), size, scale);
    far.autumn = autumn;
    let mut c = Chance::new(21);
    let strength = if dark { 1.0 } else { 0.75 };
    for (x, thick) in [(12.0, 5.5), (width * 0.49, 3.6), (width * 0.60, 5.0), (width - 172.0, 3.2), (width - 14.0, 6.0)] {
        tree(&mut far, leaves, x, thick, 0.40 * strength, &mut c);
    }
    canopy(&mut far, leaves, width, 0.48 * strength, &mut c, 1.25);
    far.soften(1.1);
    let mut near = Canvas::new(V::default(), size, scale);
    near.autumn = autumn;
    canopy(&mut near, leaves, width, 0.70 * strength, &mut c, 0.85);
    for i in 0..(width / 62.0) as usize {
        let x = (i as f32 + c.part()) * 62.0;
        strand(&mut near, leaves, x, 12.0 + 44.0 * c.part().powf(1.6), 0.66 * strength, &mut c);
    }
    near.soften(0.35);
    far.under(&near);
    far.each(|p, c| c.map(|c| c * words.leave(p)));
    far
}

fn tree(on: &mut Canvas, leaves: &Leaves, x: f32, thick: f32, alpha: f32, c: &mut Chance) {
    let mut p = v(x + c.between(-6.0, 6.0), SHORE + 6.0);
    for i in 0..9 {
        let q = v(p.x + (x - p.x) * 0.3 + c.between(-1.6, 1.6), p.y - 13.0);
        let (a, b) = (thick * (1.25 - i as f32 * 0.07), thick * (1.18 - i as f32 * 0.07));
        on.rod(p, q, (a, b), ([0.13, 0.14, 0.09], [0.36, 0.38, 0.24]), alpha);
        if i > 3 {
            let side = if i % 2 == 0 { 1.0 } else { -1.0 };
            let end = q + turned(-PI / 2.0 + side * c.between(0.7, 1.15), c.between(18.0, 34.0));
            on.rod(q, end, (thick * 0.38, thick * 0.14), ([0.13, 0.14, 0.09], [0.36, 0.38, 0.24]), alpha);
            for _ in 0..5 {
                let at = q.towards(end, c.between(0.45, 1.1));
                let one = stamp(at, c.between(0.0, TAU), c.between(6.0, 10.0), alpha);
                on.stamp(leaves.get(Kind::Herb, 1), Stamp { kin: at.x.abs(), ..one });
            }
        }
        p = q;
    }
}

/// Leaves that hang over the edge, in thick and thin places.
fn canopy(on: &mut Canvas, leaves: &Leaves, width: f32, alpha: f32, c: &mut Chance, larger: f32) {
    let mut x = -8.0;
    while x < width + 8.0 {
        // Two slow waves make it uneven, as something that nobody cuts.
        let thick = (0.5 + 0.3 * (x * 0.021 + 1.0).sin() + 0.3 * (x * 0.0083).cos()).clamp(0.08, 1.0) * if x > width - 150.0 { 0.45 } else { 1.0 };
        let at = v(x, -7.0 + c.part().powf(1.5) * 30.0 * thick * larger);
        let kind = [Kind::Ivy, Kind::Heart, Kind::Ivy, Kind::Herb][(c.part() * 4.0) as usize];
        let one = Stamp { wide: c.between(0.6, 1.0), light: c.between(0.78, 1.12), kin: x + 9.0, ..stamp(at, PI / 2.0 + c.between(-1.2, 1.2), c.between(9.0, 21.0) * larger, alpha) };
        on.stamp(leaves.get(kind, (c.part() * 5.0) as usize), one);
        x += c.between(1.6, 6.0) * larger;
    }
}

/// A thin one that hangs by itself.
fn strand(on: &mut Canvas, leaves: &Leaves, x: f32, long: f32, alpha: f32, c: &mut Chance) {
    let bend = c.between(-0.10, 0.10);
    let kind = [Kind::Ivy, Kind::Herb][usize::from(c.part() < 0.5)];
    let at = |y: f32| v(x + bend * y + 1.6 * (y * 0.12).sin(), y);
    let mut y = -2.0;
    while y < long {
        on.rod(at(y), at(y + 4.0), (0.8, 0.7), woody(STALK, on), alpha);
        y += 4.0;
    }
    let (mut y, mut side) = (3.0, 1.0);
    while y < long + 2.0 {
        let size = c.between(7.0, 13.0) * (1.0 - 0.35 * y / (long + 10.0));
        let one = Stamp { wide: c.between(0.65, 1.0), light: c.between(0.85, 1.1), kin: x.abs() + y, ..stamp(at(y), PI / 2.0 - side * c.between(0.5, 1.1), size, alpha) };
        on.stamp(leaves.get(kind, (c.part() * 5.0) as usize), one);
        side = -side;
        y += c.between(3.5, 7.5);
    }
}

// ---- What moves on the land ----

/// Leaves and stem of one climber. `seen` tells how much of it can be seen at a place.
pub fn climber(on: &mut Canvas, leaves: &Leaves, c: &Climber, seen: impl Fn(V) -> f32) {
    let line = c.line();
    let mut along = vec![0.0; line.len()];
    for i in (0..line.len() - 1).rev() {
        along[i] = along[i + 1] + (line[i] - line[i + 1]).len();
    }
    let all = along[0];
    // Each leaf with its place on the stem and the way the stem goes there.
    let mut grown: Vec<(&Leaf, V, f32, f32)> = Vec::new();
    let mut i = line.len() - 1;
    for l in c.leaves.iter().take_while(|l| l.along < all) {
        while i > 1 && along[i - 1] < l.along {
            i -= 1;
        }
        let (a, b) = (line[i - 1], line[i]);
        let part = ((along[i - 1] - l.along) / (along[i - 1] - along[i]).max(1e-4)).clamp(0.0, 1.0);
        let at = a.towards(b, part);
        // Those that are just coming out of the edge are still small.
        let size = ((all - l.along + 10.0) / 26.0).clamp(0.35, 1.0);
        if at.y > -14.0 {
            grown.push((l, at, (b.y - a.y).atan2(b.x - a.x), size));
        }
    }
    let one = |on: &mut Canvas, (l, at, way, size): &(&Leaf, V, f32, f32)| {
        let way = way + l.side * (1.05 + l.turn);
        let way = way + 0.55 * (PI / 2.0 - way).sin() + l.swing;
        let alpha = seen(*at);
        let (long, roll) = (l.size * size, l.tilt + l.sway);
        let foot = *at + turned(way - 0.25 * l.side, long * 0.34);
        on.rod(*at, foot, (0.5, 0.38), woody(STALK, on), alpha);
        let light = (1.0 + 0.16 * roll.sin() * l.side - 0.08 * (way - 0.9).cos()) * if l.front { 1.0 } else { 0.8 };
        let how = Stamp { at: foot, angle: way, length: long * 1.12, long: 1.0 - 0.22 * (roll * 1.3).sin().abs(), wide: roll.cos(), light, alpha, kin: l.along + 40.0 * (c.side + 1.0) };
        // Its own shadow lifts it off what is behind it.
        on.stamp(leaves.get(l.kind, l.pick), Stamp { at: foot + v(1.2, 2.0), light: 0.0, alpha: alpha * 0.20, ..how });
        on.stamp(leaves.get(l.kind, l.pick), how);
    };
    grown.iter().filter(|g| !g.0.front).for_each(|g| one(on, g));
    for (i, w) in line.windows(2).enumerate() {
        // Thicker where it comes from, and at its joints.
        let thick = |i: usize| (0.80 + 0.45 * along[i] / all.max(1.0)) * (1.0 + 0.22 * (-(((along[i] % 11.0) - 5.5) / 1.1).powi(2)).exp());
        on.rod(w[0], w[1], (thick(i), thick(i + 1)), woody(BARK, on), seen(w[0]));
    }
    for (l, at, way, size) in grown.iter().filter(|g| g.0.tendril && g.3 > 0.6) {
        tendril(on, *at, way - l.side * 1.3 + l.swing * 0.6, 17.0 * size, l.side, seen(*at));
    }
    grown.iter().filter(|g| g.0.front).for_each(|g| one(on, g));
    for (l, at, _, size) in grown.iter().filter(|g| g.0.flower && g.3 > 0.5) {
        let how = Stamp { wide: (l.sway * 0.8).cos(), ..stamp(*at + v(l.side * 2.5, 2.0), l.turn * 5.0 + l.swing * 0.5, 5.2 * size * (1.0 - 0.8 * on.autumn), seen(*at)) };
        on.stamp(&leaves.blossoms[l.pick % 2], how);
    }
}

fn tendril(on: &mut Canvas, at: V, way: f32, size: f32, side: f32, alpha: f32) {
    let mut p = at;
    for i in 0..26 {
        let t = i as f32 / 25.0;
        let q = p + turned(way + side * t.powf(2.4) * 12.0, size * 0.10 * (1.0 - t * 0.8));
        on.rod(p, q, (0.42 - 0.2 * t, 0.42 - 0.2 * t), woody(TENDRIL, on), alpha);
        p = q;
    }
}

/// TickLet lies in the plants: a stem goes around behind it, and here is one that is `out` beyond its edge. From the
/// left climber at 0 past the lower edge to the right one at 1.
fn rim(size: V, out: f32, t: f32) -> V {
    let (r, flat) = (size.y / 2.0, (size.x - size.y).max(0.0));
    // So far around each round end.
    const BOW: f32 = 2.58;
    let all = 2.0 * BOW * r + flat;
    let (along, r2) = (t.clamp(0.0, 1.0) * all, r + out);
    if along < BOW * r {
        let a = PI / 2.0 + BOW - along / r;
        v(-flat / 2.0 + a.cos() * r2, a.sin() * r2)
    } else if along < BOW * r + flat {
        v(-flat / 2.0 + along - BOW * r, r2)
    } else {
        let a = PI / 2.0 - (along - BOW * r - flat) / r;
        v(flat / 2.0 + a.cos() * r2, a.sin() * r2)
    }
}

/// Leaves and stems behind TickLet that carry it, seen from its middle.
pub fn nest(on: &mut Canvas, leaves: &Leaves, g: &Garden, place: &Place) {
    let (part, size, small) = (ease(g.grasp()), place.size, small(place));
    let there = |t: f32| (part * 1.25 - 2.0 * t.min(1.0 - t)).clamp(0.0, 0.25) * 4.0;
    // It sags a little, more on the left.
    let out = |t: f32| small * (0.6 + 2.6 * (t * PI).sin().powi(2) + 1.1 * (t * 17.0 + 1.0).sin());
    let lean = g.lean();
    let sprig = |on: &mut Canvas, t: f32, long: f32, side: f32| {
        let mut p = rim(size, out(t), t);
        let mut way = PI / 2.0 + side * 0.5 + lean;
        for i in 0..9 {
            let q = p + turned(way, long * small * there(t) / 9.0);
            on.rod(p, q, (0.62, 0.5), woody(STALK, on), 1.0);
            if i % 2 == 1 {
                let one = Stamp { wide: 0.8, kin: t * 90.0 + i as f32, ..stamp(q, way + if i % 4 == 1 { 0.9 } else { -0.9 }, (9.5 - i as f32 * 0.5) * small * there(t), 1.0) };
                on.stamp(leaves.get(Kind::Ivy, i), one);
            }
            (p, way) = (q, way + (PI / 2.0 + lean * 1.4 - way) * 0.22);
        }
        on.stamp(leaves.get(Kind::Ivy, 4), Stamp { kin: t * 50.0, ..stamp(p, way, 7.5 * small * there(t), 1.0) });
    };
    sprig(on, 0.30, 15.0, 0.7);
    sprig(on, 0.80, 9.0, -0.6);
    for i in 0..60 {
        let (a, b) = (i as f32 / 60.0, (i + 1) as f32 / 60.0);
        if there(a) > 0.0 {
            on.rod(rim(size, out(a), a), rim(size, out(b), b), (1.05 * small, 1.05 * small), woody(BARK, on), there(a));
        }
    }
    let mut c = Chance::new(29);
    let mut t = 0.02;
    while t < 0.99 {
        // Crowded at both ends, with a few below.
        let middle = (t * PI).sin().powi(3);
        let at = rim(size, out(t) - 2.0 * small, t);
        let outwards = (at.y * 1.15).atan2(at.x * if place.size.x > 1.3 * place.size.y { 0.42 } else { 1.0 });
        let way = outwards + c.between(-0.85, 0.85) + lean * 0.8;
        let long = (c.between(8.5, 15.0) - 2.5 * middle) * small * there(t);
        let one = Stamp { wide: c.between(0.62, 0.98), light: c.between(0.74, 1.06), kin: t * 100.0, ..stamp(at, way, long, 1.0) };
        on.stamp(leaves.get(if c.part() < 0.6 { Kind::Heart } else { Kind::Ivy }, (c.part() * 5.0) as usize), one);
        t += c.between(0.018, 0.045) * (1.0 + 1.5 * middle);
    }
}

fn small(place: &Place) -> f32 {
    if place.seated { 0.62 } else { 1.0 }
}

/// The little that lies in front of TickLet, beside its digits: a stem that winds over one end, a tendril at the other.
pub fn grasp(on: &mut Canvas, leaves: &Leaves, g: &Garden, place: &Place) {
    let (part, size, small, lean) = (ease(g.grasp()), place.size, small(place), g.lean());
    let shadow = ([0.0; 3], [0.0; 3]);
    // Over the upper left end, from the climber down to the stem behind it.
    let (a, b) = (rim(size, 2.0 * small, 0.035), rim(size, 1.5 * small, 0.25));
    let bend = v(size.y * 0.16, -size.y * 0.02);
    let point = |t: f32| a.towards(b, t) + bend * (t * PI).sin();
    let shown = (12.0 * part) as usize;
    for (shift, thick, ink, alpha) in [(v(0.8, 1.2), 1.2, shadow, 0.25), (V::default(), 0.95, woody(BARK, on), 1.0)] {
        for i in 0..shown {
            let (t, u) = (i as f32 / 12.0, (i + 1) as f32 / 12.0);
            on.rod(point(t) + shift, point(u) + shift, (thick * small, thick * small * 0.92), ink, alpha);
        }
    }
    let right = rim(size, 1.0 * small, 0.965);
    let low = rim(size, 0.5, 0.83);
    if part > 0.5 {
        tendril(on, low, -2.35 + lean, 15.0 * small * part, 1.0, part);
        tendril(on, point(0.4), 0.35 + lean, 11.0 * small * part, -1.0, part);
    }
    let one = |on: &mut Canvas, at: V, way: f32, long: f32, kind: Kind, pick: usize| {
        let how = Stamp { wide: 0.84, light: 1.05, kin: way.abs() * 20.0 + long, ..stamp(at, way + lean, long * small * part, 1.0) };
        on.stamp(leaves.get(kind, pick), Stamp { at: how.at + v(1.0, 1.7), light: 0.0, alpha: 0.26, ..how });
        on.stamp(leaves.get(kind, pick), how);
    };
    one(on, point(0.62), 2.45, 8.5, Kind::Ivy, 3);
    one(on, point(0.04), 2.75, 13.0, Kind::Heart, 0);
    one(on, point(0.10), 0.62, 9.5, Kind::Heart, 3);
    one(on, right, 0.55, 12.5, Kind::Heart, 2);
    one(on, right + v(-1.5 * small, 0.5), 2.2, 8.0, Kind::Ivy, 4);
    one(on, low + v(0.0, 1.0), 0.9, 8.5, Kind::Heart, 4);
}

/// Leaves that come down in autumn.
pub fn litter(on: &mut Canvas, leaves: &Leaves, l: &Litter) {
    let one = Stamp { wide: l.tilt.cos(), kin: l.size * 7.0, ..stamp(l.at, l.angle, l.size, l.seen()) };
    on.stamp(leaves.get(l.kind, l.pick), one);
}

// ---- Animals ----

/// A small round songbird that beats its wings.
pub fn bird(on: &mut Canvas, a: &Animal) {
    let (s, look, alpha) = (a.size * 1.05, a.facing, 1.0);
    let tilt = (a.speed.y / 260.0).clamp(-0.5, 0.5);
    let p = |x: f32, y: f32| a.at + v(x * look, y + x * tilt) * s;
    let (blue, belly): ((Rgb, Rgb), (Rgb, Rgb)) = (([0.10, 0.25, 0.38], [0.42, 0.68, 0.84]), ([0.70, 0.48, 0.27], [0.99, 0.86, 0.66]));
    let beat = (a.beat * TAU).sin();
    let wing = |on: &mut Canvas, far: bool| {
        let (root, colour) = (p(-0.5, -1.2), if far { [0.12, 0.27, 0.38] } else { [0.24, 0.47, 0.63] });
        for i in 0..6 {
            let t = i as f32 / 5.0;
            // Feathers fan out from the front of the wing to its back.
            let up = -beat * 1.05 - 0.15 + t * 0.62;
            let way = v(-(up.cos()) * look * (0.55 + 0.45 * t), up.sin()) * (s * (10.5 - 3.6 * t));
            let side = v(-way.y, way.x) * 0.14;
            on.plate(&[root, root + way * 0.55 + side, root + way, root + way * 0.55 - side], mix(colour, [0.72, 0.86, 0.94], 0.30 * (1.0 - t)), alpha);
        }
    };
    wing(on, true);
    for k in [-0.9, 0.0, 0.9] {
        on.plate(&[p(-3.6, 0.2), p(-10.0, 1.4 + k), p(-9.4, 2.2 + k)], [0.16, 0.34, 0.48], alpha);
    }
    on.rod(p(-3.4, 0.4), p(1.8, 0.0), (1.9 * s, 3.1 * s), blue, alpha);
    on.rod(p(-1.6, 1.5), p(2.0, 1.2), (1.3 * s, 2.1 * s), belly, alpha);
    on.rod(p(3.8, -2.2), p(4.1, -2.2), (2.3 * s, 2.3 * s), blue, alpha);
    on.rod(p(4.7, -1.4), p(4.8, -1.3), (1.2 * s, 1.2 * s), belly, alpha);
    on.plate(&[p(6.0, -2.7), p(8.6, -1.8), p(6.0, -1.3)], [0.93, 0.66, 0.22], alpha);
    on.rod(p(4.8, -2.8), p(4.8, -2.8), (0.55 * s, 0.55 * s), ([0.03; 3], [0.10; 3]), alpha);
    wing(on, false);
}

/// A slender fish whose body follows its tail like a wave.
pub fn fish(on: &mut Canvas, a: &Animal, dark: bool) {
    let (s, look, alpha) = (a.size * 1.25, if a.facing.abs() < 0.25 { 0.25 * a.facing.signum() } else { a.facing }, 1.0);
    let tilt = (a.speed.y / 200.0).clamp(-0.7, 0.7);
    let back = |i: f32| {
        let bend = (a.beat * TAU - i * 0.75).sin() * 0.32 * i * i / 9.0;
        a.at + v((7.0 - i * 2.5) * look, bend * 1.5 + (7.0 - i * 2.5) * tilt) * s
    };
    let body: (Rgb, Rgb) = match (a.size * 100.0) as i32 % 3 {
        0 => ([0.86, 0.36, 0.10], [1.0, 0.78, 0.42]),
        1 => ([0.16, 0.45, 0.58], [0.76, 0.94, 0.95]),
        _ => ([0.82, 0.55, 0.14], [1.0, 0.92, 0.60]),
    };
    let fin = mix(body.0, body.1, 0.55);
    let (tail, end) = (back(5.0), back(6.6));
    let up = v(0.0, s);
    on.plate(&[tail, end - up * 3.6, end + v(1.4 * look * s, 0.0) - up * 0.6], fin, alpha * 0.85);
    on.plate(&[tail, end + up * 3.4, end + v(1.4 * look * s, 0.0) + up * 0.6], fin, alpha * 0.85);
    on.plate(&[back(1.6) - up * 2.4, back(2.7) - up * 4.6, back(3.9) - up * 1.4], fin, alpha * 0.75);
    on.plate(&[back(2.6) + up * 2.0, back(3.6) + up * 3.6, back(4.0) + up * 1.2], fin, alpha * 0.75);
    let thick = [1.3, 2.5, 3.0, 2.8, 2.1, 1.2, 0.8];
    for i in 0..5 {
        on.rod(back(i as f32), back(i as f32 + 1.0), (thick[i] * s, thick[i + 1] * s), body, alpha);
    }
    let paddle = back(2.1) + up * 0.9;
    let flap = 1.0 + 0.6 * (a.beat * TAU * 0.7).sin();
    on.plate(&[paddle, paddle + v(-3.4 * look, 0.8 + flap) * s, paddle + v(-1.6 * look, 2.0 + flap) * s], mix(fin, [1.0; 3], 0.2), alpha * 0.85);
    let eye = back(0.55) - up * 0.45;
    on.rod(eye, eye, (0.75 * s, 0.75 * s), ([0.95; 3], [1.0; 3]), alpha);
    on.rod(eye, eye, (0.42 * s, 0.42 * s), ([0.02; 3], [if dark { 0.1 } else { 0.05 }; 3]), alpha);
}

// ---- The water ----

/// Light from above, as white that is more or less solid.
pub fn rays(on: &mut Canvas, dark: bool) {
    let strength = if dark { 0.10 } else { 0.42 };
    on.each(|p, _| {
        let one = |slope: f32, every: f32, start: f32| ((p.x + p.y * slope) * every + start).sin().max(0.0).powi(6);
        let a = (one(0.55, 0.045, 0.0) + one(0.42, 0.071, 2.0) + one(0.6, 0.029, 4.0)) * (-p.y / 110.0).exp() * strength;
        [a.min(1.0); 4]
    });
}

/// The edge of the water, with the rings of bubbles that have reached it.
pub fn surface(on: &mut Canvas, g: &Garden) {
    let strength = (g.depth() * 3.0).min(1.0);
    on.each(|p, _| {
        let off = p.y - SHORE - 1.0 - g.wave(p.x);
        let a = (-(off / 1.1).powi(2)).exp() * 0.6 * strength;
        [0.74 * a, 0.92 * a, 0.95 * a, a]
    });
    for r in g.rings() {
        on.ring(v(r.x, SHORE + 1.0), r.radius * (1.0 + 3.0 * r.age), 0.7 * (1.0 - r.age));
    }
}
