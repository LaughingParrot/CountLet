//! Autumn, while the timer is paused: the leaves turn, and some of them come down.

use super::{ease, v, Chance, Kind, SHORE, V};

/// How long the leaves need to turn, and to be green again.
const TURNS: f32 = 2.6;
const GREENS: f32 = 1.4;
/// So many leaves fall, over this time.
const LEAVES: u32 = 14;
const FALLS_OVER: f32 = 6.0;

/// A leaf on its way down.
#[derive(Debug, Clone, Copy)]
pub struct Litter {
    pub at: V,
    pub size: f32,
    pub kind: Kind,
    pub pick: usize,
    /// How it lies in the air: turned in the plane, and out of it.
    pub angle: f32,
    pub tilt: f32,
    pace: f32,
    phase: f32,
}

impl Litter {
    /// How much of it can be seen, from 0 to 1. It is gone before it reaches the page.
    pub fn seen(&self) -> f32 {
        ease((SHORE - 4.0 - self.at.y) / 22.0)
    }

    /// It glides from side to side, quickest in the middle.
    fn step(&mut self, dt: f32, time: f32) {
        let t = time * self.pace + self.phase;
        self.at = self.at + v(34.0 * t.sin(), 15.0 + 11.0 * t.cos().abs()) * dt;
        self.angle = 1.6 + 0.8 * t.cos();
        self.tilt = 0.9 * (t * 1.3).sin();
    }
}

#[derive(Default)]
pub struct Season {
    paused: bool,
    /// From 0 in summer to 1 in autumn.
    turned: f32,
    to_fall: u32,
    due: f32,
    pub litter: Vec<Litter>,
}

impl Season {
    /// True if that is something new.
    pub fn set(&mut self, paused: bool) -> bool {
        if self.paused == paused {
            return false;
        }
        self.paused = paused;
        self.to_fall = if paused { LEAVES } else { 0 };
        self.due = 0.8;
        true
    }

    /// At once, where nothing moves.
    pub fn finish(&mut self) {
        self.turned = if self.paused { 1.0 } else { 0.0 };
        self.to_fall = 0;
    }

    pub fn autumn(&self) -> f32 {
        self.turned
    }

    /// `width` is where leaves can fall.
    pub fn step(&mut self, dt: f32, time: f32, width: f32, chance: &mut Chance) {
        self.turned = if self.paused { (self.turned + dt / TURNS).min(1.0) } else { (self.turned - dt / GREENS).max(0.0) };
        if self.to_fall > 0 {
            self.due -= dt;
            if self.due <= 0.0 {
                self.to_fall -= 1;
                self.due += FALLS_OVER / LEAVES as f32 * chance.between(0.4, 1.6);
                let kind = [Kind::Ivy, Kind::Heart, Kind::Herb][(chance.part() * 3.0) as usize % 3];
                self.litter.push(Litter {
                    at: v(chance.between(0.0, width), chance.between(2.0, 14.0)),
                    size: chance.between(8.0, 13.0),
                    kind,
                    pick: (chance.part() * 5.0) as usize,
                    angle: 0.0,
                    tilt: 0.0,
                    pace: chance.between(1.7, 2.5),
                    phase: chance.between(0.0, 6.0),
                });
            }
        }
        self.litter.iter_mut().for_each(|l| l.step(dt, time));
        self.litter.retain(|l| l.at.y < SHORE - 4.0);
    }

    pub fn is_still(&self) -> bool {
        self.turned == (if self.paused { 1.0 } else { 0.0 }) && self.to_fall == 0 && self.litter.is_empty()
    }
}
