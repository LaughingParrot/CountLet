//! Turns the calculations into small pictures with their places. Each thing that moves has one of its own, so that
//! only little of the window has to be drawn again.

use super::{canvas::Canvas, leaves::Leaves, scene::{self, Words}};
use crate::Sprig;
use countlet_core::garden::{v, Climber, Garden, Place, Species, SHORE, V};
use slint::Image;
use std::collections::BTreeMap;

/// How far leaves and tendrils reach beyond their stem.
const LEAVES: f32 = 25.0;
const ANIMAL: f32 = 17.0;
/// The bits on TickLet reach that far beyond it.
const HOLD: f32 = 21.0;
/// The surface of the water, with room for the waves.
const EDGE: (f32, f32) = (SHORE - 9.0, 20.0);
/// The light reaches so far down, and is a little wider than the window because it drifts.
const RAYS: f32 = 330.0;
const DRIFT: f32 = 24.0;

pub struct Painter {
    leaves: Leaves,
    /// Of each size that was needed so far.
    bubbles: BTreeMap<u32, Image>,
    /// The light in the water with the width it was made for, only while there is water.
    rays: Option<(f32, bool, Sprig)>,
    scale: f32,
    /// From 0 in summer to 1 in autumn.
    pub autumn: f32,
}

impl Painter {
    pub fn new(scale: f32) -> Painter {
        Painter { leaves: Leaves::draw(), bubbles: BTreeMap::new(), rays: None, scale, autumn: 0.0 }
    }

    /// The window is on a screen with another scale.
    pub fn set_scale(&mut self, scale: f32) {
        if self.scale != scale {
            self.scale = scale;
            self.bubbles.clear();
            self.rays = None;
        }
    }

    pub fn still(&self, width: f32, words: Words, dark: bool, autumn: f32) -> Image {
        scene::backdrop(&self.leaves, width, words, dark, autumn, self.scale).image()
    }

    /// Something painted on a canvas from `a` to `b`, which starts at a whole pixel of the screen.
    fn sprig(&self, a: V, b: V, seen: f32, paint: impl FnOnce(&mut Canvas)) -> Sprig {
        let from = v((a.x * self.scale).floor() / self.scale, (a.y * self.scale).floor() / self.scale);
        let mut on = Canvas::new(from, v((b.x - from.x).max(0.1), (b.y - from.y).max(0.1)), self.scale);
        on.autumn = self.autumn;
        paint(&mut on);
        Sprig { x: from.x, y: from.y, w: on.w as f32 / self.scale, h: on.h as f32 / self.scale, picture: on.image(), seen }
    }

    /// Nothing if it would lie outside of `area`.
    fn within(&self, (a, b): (V, V), area: (V, V), seen: f32, paint: impl FnOnce(&mut Canvas)) -> Option<Sprig> {
        let a = v(a.x.max(area.0.x), a.y.max(area.0.y));
        let b = v(b.x.min(area.1.x), b.y.min(area.1.y));
        (a.x < b.x && a.y < b.y).then(|| self.sprig(a, b, seen, paint))
    }

    fn bubble(&mut self, at: V, radius: f32) -> Sprig {
        let size = (radius * self.scale * 2.0).round().max(2.0);
        let side = (size * 0.5 + 1.0) / self.scale;
        let scale = self.scale;
        let picture = self.bubbles.entry(size as u32).or_insert_with(|| {
            let mut on = Canvas::new(V::default(), v(2.0 * side, 2.0 * side), scale);
            on.bubble(v(side, side), size * 0.5 / scale, 1.0);
            on.image()
        });
        let long = picture.size().width as f32 / scale;
        Sprig { x: at.x - side, y: at.y - side, w: long, h: long, picture: picture.clone(), seen: 1.0 }
    }

    /// Climbers, birds and drops in the status area.
    pub fn land(&mut self, g: &Garden, width: f32, words: Words) -> Vec<Sprig> {
        let area = (V::default(), v(width, SHORE));
        let near = |p: V| words.leave(p).max(1.0 - (p - g.at()).len() / 130.0);
        let climbers = g.climbers().iter().filter_map(|c| self.within(around(c), area, 1.0, |on| scene::climber(on, &self.leaves, c, near)));
        let birds = g.animals().iter().filter(|a| a.species == Species::Bird);
        let birds = birds.filter_map(|a| self.within(about(a.at, ANIMAL), area, a.seen(), |on| scene::bird(on, a)));
        let litter = g.litter().iter().filter_map(|l| self.within(about(l.at, ANIMAL), area, words.leave(l.at), |on| scene::litter(on, &self.leaves, l)));
        let mut all: Vec<_> = climbers.chain(litter).chain(birds).collect();
        all.extend(g.drops().iter().map(|d| self.bubble(d.at, d.radius * 1.2)));
        all
    }

    /// Torn plants, bubbles and fish.
    pub fn under(&mut self, g: &Garden, width: f32, height: f32, dark: bool) -> Vec<Sprig> {
        let area = (V::default(), v(width, height));
        let torn = g.fallen().filter_map(|(c, seen)| self.within(around(c), area, seen * scene::SUNK, |on| scene::climber(on, &self.leaves, c, |_| 1.0)));
        let fish = g.animals().iter().filter(|a| a.species == Species::Fish);
        let fish = fish.filter_map(|a| self.within(about(a.at, ANIMAL), area, a.seen(), |on| scene::fish(on, a, dark)));
        let mut all: Vec<_> = torn.chain(fish).collect();
        all.extend(g.bubbles().iter().map(|b| self.bubble(b.at, b.radius)));
        all
    }

    /// What lies behind TickLet and on it, with the places seen from the middle of it.
    pub fn hold(&self, g: &Garden, place: &Place) -> [Sprig; 2] {
        if g.grasp() <= 0.0 {
            return Default::default();
        }
        let half = v(place.size.x / 2.0 + HOLD, place.size.y / 2.0 + HOLD);
        [
            self.sprig(half * -1.0, half, 1.0, |on| scene::nest(on, &self.leaves, g, place)),
            self.sprig(half * -1.0, half, 1.0, |on| scene::grasp(on, &self.leaves, g, place)),
        ]
    }

    pub fn edge(&self, g: &Garden, width: f32) -> Sprig {
        if g.depth() <= 0.0 && g.rings().is_empty() {
            return Sprig::default();
        }
        self.sprig(v(0.0, EDGE.0), v(width, EDGE.0 + EDGE.1), 1.0, |on| scene::surface(on, g))
    }

    pub fn rays(&mut self, g: &Garden, width: f32, dark: bool) -> Sprig {
        if g.depth() <= 0.0 {
            self.rays = None;
            return Sprig::default();
        }
        if self.rays.as_ref().is_none_or(|(w, d, _)| (*w, *d) != (width, dark)) {
            let new = self.sprig(V::default(), v(width + 2.0 * DRIFT, RAYS), 1.0, |on| scene::rays(on, dark));
            self.rays = Some((width, dark, new));
        }
        let mut rays = self.rays.as_ref().map(|r| r.2.clone()).unwrap_or_default();
        rays.x = DRIFT * ((g.time() * 0.35).sin() - 1.0);
        rays
    }
}

fn about(at: V, reach: f32) -> (V, V) {
    (at - v(reach, reach), at + v(reach, reach))
}

/// The room that a climber needs.
fn around(c: &Climber) -> (V, V) {
    let far = (v(f32::MAX, f32::MAX), v(f32::MIN, f32::MIN));
    let (a, b) = c.line().iter().fold(far, |(a, b), p| (v(a.x.min(p.x), a.y.min(p.y)), v(b.x.max(p.x), b.y.max(p.y))));
    (a - v(LEAVES, LEAVES), b + v(LEAVES, LEAVES))
}
