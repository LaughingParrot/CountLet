//! The water: how blue it is, its surface, and the bubbles that rise to it.

use super::{v, Chance, SHORE, V};

/// TickLet is this far below the surface when the water is as blue as it gets.
const DEEP: f32 = 260.0;
const MOST_BUBBLES: usize = 34;

#[derive(Debug, Clone, Copy)]
pub struct Bubble {
    pub at: V,
    /// From its middle.
    pub radius: f32,
    phase: f32,
    drift: f32,
}

/// What splashes up from the surface.
#[derive(Debug, Clone, Copy)]
pub struct Drop {
    pub at: V,
    pub radius: f32,
    speed: V,
}

/// Where a bubble has reached the surface.
#[derive(Debug, Clone, Copy)]
pub struct Ring {
    pub x: f32,
    pub radius: f32,
    /// From 0 to 1, when it is gone.
    pub age: f32,
}

pub struct Water {
    pub depth: f32,
    pub bubbles: Vec<Bubble>,
    pub drops: Vec<Drop>,
    pub rings: Vec<Ring>,
    splashes: Vec<(f32, f32)>,
    wanted: f32,
    due: f32,
    chance: Chance,
}

impl Default for Water {
    fn default() -> Self {
        let (bubbles, drops, rings, splashes) = Default::default();
        Water { depth: 0.0, bubbles, drops, rings, splashes, wanted: 0.0, due: 0.0, chance: Chance::new(7) }
    }
}

impl Water {
    /// Something went through the surface, downwards or up.
    pub fn splash(&mut self, at: V, size: V, time: f32, down: bool) {
        self.splashes.push((at.x, time));
        let c = &mut self.chance;
        for _ in 0..if down { 12 } else { 6 } {
            let speed = v(c.between(-60.0, 60.0), -c.between(60.0, 180.0));
            self.drops.push(Drop { at: v(at.x + c.between(-0.4, 0.4) * size.x, SHORE), radius: c.between(0.6, 1.5), speed });
        }
        if down {
            for _ in 0..20 {
                self.bubble(at, size, 0.0);
            }
        }
    }

    fn bubble(&mut self, at: V, size: V, drift: f32) {
        if self.bubbles.len() < MOST_BUBBLES {
            let c = &mut self.chance;
            let at = at + v(c.between(-0.45, 0.45) * size.x, c.between(0.0, 0.5) * size.y);
            self.bubbles.push(Bubble { at, radius: 0.9 + 3.3 * c.part().powf(2.2), phase: c.between(0.0, 6.0), drift });
        }
    }

    /// `inside` is TickLet with its size and speed while it is in the water.
    pub fn step(&mut self, dt: f32, time: f32, inside: Option<(V, V, V)>) {
        self.wanted = inside.map_or(0.0, |(at, ..)| ((at.y - SHORE) / DEEP).clamp(0.0, 1.0));
        self.depth += (self.wanted - self.depth) * (3.2 * dt).min(1.0);
        if inside.is_none() && self.depth < 0.004 {
            self.depth = 0.0;
        }
        if let Some((at, size, speed)) = inside {
            // One that is held still lets no air out.
            if speed.len() > 6.0 {
                self.due += dt * (3.0 + speed.len() * 0.08);
            }
            while self.due > 1.0 {
                self.due -= 1.0;
                self.bubble(at, size, -speed.x * 0.1);
            }
        }
        for b in &mut self.bubbles {
            b.drift -= b.drift * 2.0 * dt;
            let wobble = (time * (7.0 - b.radius) + b.phase).sin() * (5.0 + b.radius * 2.0);
            b.at = b.at + v(b.drift + wobble, -(26.0 + 17.0 * b.radius)) * dt;
            b.radius *= 1.0 + 0.05 * dt;
        }
        let rings = &mut self.rings;
        self.bubbles.retain(|b| {
            let under = b.at.y - b.radius > SHORE + 1.0;
            if !under {
                rings.push(Ring { x: b.at.x, radius: b.radius, age: 0.0 });
            }
            under
        });
        rings.iter_mut().for_each(|r| r.age += dt / 0.35);
        rings.retain(|r| r.age < 1.0);
        for d in &mut self.drops {
            d.speed.y += 700.0 * dt;
            d.at = d.at + d.speed * dt;
        }
        self.drops.retain(|d| d.at.y < SHORE + 1.0);
        self.splashes.retain(|(_, since)| time - since < 2.2);
    }

    pub fn wave(&self, x: f32, time: f32) -> f32 {
        let usual = 1.3 * (x * 0.06 + time * 2.2).sin() + 0.7 * (x * 0.13 - time * 3.0).sin();
        let splash = |(at, since): &(f32, f32)| {
            let (age, out) = (time - since, (x - at).abs());
            let front = out - 95.0 * age;
            6.0 * (-age * 2.6).exp() * (front * 0.13).cos() * (-(front / 34.0).powi(2)).exp()
        };
        usual * self.depth.sqrt() - self.splashes.iter().map(splash).sum::<f32>()
    }

    pub fn is_steady(&self) -> bool {
        (self.wanted - self.depth).abs() < 0.004 && self.drops.is_empty() && self.rings.is_empty() && self.splashes.is_empty()
    }

    pub fn is_still(&self) -> bool {
        self.depth == 0.0 && self.bubbles.is_empty() && self.is_steady()
    }
}
