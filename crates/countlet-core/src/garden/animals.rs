//! Fish that bring TickLet up through the water, and birds that carry it into the title bar.

use super::{ease, v, Chance, V};

/// Birds stay this far below the upper edge while they carry, or nobody would see them.
const HEADROOM: f32 = 11.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Species {
    Fish,
    Bird,
}

#[derive(Debug, Clone, Copy)]
pub struct Animal {
    pub species: Species,
    pub at: V,
    pub speed: V,
    /// Compared with a usual one.
    pub size: f32,
    /// Of its tail or its wings, in turns.
    pub beat: f32,
    /// Which way it looks, -1 or 1, and between while it turns.
    pub facing: f32,
    /// Its place at TickLet, in halves of its size from the middle.
    spot: V,
    /// How long it has been leaving.
    away: Option<f32>,
}

impl Animal {
    const LEAVES_IN: f32 = 1.3;

    /// How much of it can be seen, from 0 to 1.
    pub fn seen(&self) -> f32 {
        1.0 - ease(self.away.unwrap_or(0.0) / Self::LEAVES_IN)
    }

    fn step(&mut self, dt: f32, ticklet: (V, V, V), time: f32) {
        let (at, size, speed) = ticklet;
        let fish = self.species == Species::Fish;
        let side = if self.spot.x < 0.0 { -1.0 } else { 1.0 };
        let wanted = match &mut self.away {
            Some(age) => {
                *age += dt;
                if fish { v(side * 150.0, 55.0 + 25.0 * (time * 3.0).sin()) } else { v(side * 190.0, -120.0) }
            }
            None => {
                let reach = if fish { v(0.0, 7.0) } else { v(side * 9.0, -3.0 + 2.5 * (self.beat * std::f32::consts::TAU).cos()) };
                let mut there = at + v(self.spot.x * size.x / 2.0, self.spot.y * size.y / 2.0) + reach;
                if !fish {
                    there.y = there.y.max(HEADROOM);
                }
                speed + (there - self.at) * 9.0
            }
        };
        self.speed = self.speed + (wanted - self.speed) * (if self.away.is_some() { 3.5 } else { 14.0 } * dt).min(1.0);
        self.at = self.at + self.speed * dt;
        let effort = self.speed.len() / 90.0;
        self.beat += dt * if fish { 1.6 + effort.min(3.0) } else { 6.5 + effort.min(2.0) };
        let looks = if self.speed.x.abs() > 8.0 { self.speed.x.signum() } else { self.facing.signum() };
        self.facing += (looks - self.facing) * (9.0 * dt).min(1.0);
    }
}

#[derive(Default)]
pub struct Animals(Vec<Animal>);

impl Animals {
    pub fn all(&self) -> &[Animal] {
        &self.0
    }

    /// They come to help, unless such ones are already there.
    pub fn call(&mut self, species: Species, at: V, chance: &mut Chance) {
        if self.0.iter().any(|a| a.species == species && a.away.is_none()) {
            return;
        }
        self.leave();
        let spots: &[(f32, f32)] = match species {
            Species::Fish => &[(-0.62, 1.0), (0.05, 1.15), (0.66, 1.0)],
            Species::Bird => &[(-1.0, -0.2), (1.0, -0.2)],
        };
        for (x, y) in spots {
            let side = if *x < 0.0 { -1.0 } else { 1.0 };
            let from = match species {
                Species::Fish => v(side * chance.between(110.0, 170.0), chance.between(50.0, 100.0)),
                Species::Bird => v(side * chance.between(60.0, 90.0), -chance.between(12.0, 30.0)),
            };
            self.0.push(Animal {
                species,
                at: at + from,
                speed: V::default(),
                size: chance.between(0.82, 1.18),
                beat: chance.part(),
                facing: -side,
                spot: v(*x, *y),
                away: None,
            });
        }
    }

    /// Their work is done.
    pub fn leave(&mut self) {
        for a in &mut self.0 {
            a.away.get_or_insert(0.0);
        }
    }

    /// `ticklet` is its middle, its size and its speed.
    pub fn step(&mut self, dt: f32, ticklet: (V, V, V), time: f32) {
        self.0.iter_mut().for_each(|a| a.step(dt, ticklet, time));
        self.0.retain(|a| a.seen() > 0.0);
    }
}
