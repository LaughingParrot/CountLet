//! The plants that hold TickLet in the settings window, and the water below them: how everything there moves.
//!
//! All lengths are in pixels before display scaling, from the top left of the area beside the menu. The status area
//! is the land, and what is below it the water. Nothing here draws or knows a window.

mod animals;
mod climber;
mod season;
mod water;

pub use animals::{Animal, Species};
pub use climber::{Climber, Kind, Leaf};
pub use season::Litter;
pub use water::{Bubble, Drop, Ring};

use animals::Animals;
use climber::Fallen;
use season::Season;
use std::ops::{Add, Mul, Sub};
use water::Water;

/// Where the land ends and the water begins.
pub const SHORE: f32 = 100.0;
/// One step of the calculation, in seconds. It does not depend on how often the screen is drawn.
const STEP: f32 = 1.0 / 240.0;
/// After a pause, such as a busy computer, it goes on from where it was instead of catching up.
const MOST_AT_ONCE: f32 = 0.05;
const WEIGHT: f32 = 900.0;
/// How long the plants need to wind around TickLet.
const CATCHING: f32 = 0.45;
/// From further away the birds bring TickLet home, and set it down when it is this near.
const FAR: f32 = 90.0;
const NEAR: f32 = 9.0;
/// How long the air stays in motion after something has moved.
const BREEZE: f32 = 1.4;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct V {
    pub x: f32,
    pub y: f32,
}

pub const fn v(x: f32, y: f32) -> V {
    V { x, y }
}

impl V {
    pub fn len(self) -> f32 {
        self.x.hypot(self.y)
    }

    pub fn towards(self, to: V, part: f32) -> V {
        self + (to - self) * part
    }
}

impl Add for V {
    type Output = V;
    fn add(self, o: V) -> V {
        v(self.x + o.x, self.y + o.y)
    }
}

impl Sub for V {
    type Output = V;
    fn sub(self, o: V) -> V {
        v(self.x - o.x, self.y - o.y)
    }
}

impl Mul<f32> for V {
    type Output = V;
    fn mul(self, by: f32) -> V {
        v(self.x * by, self.y * by)
    }
}

/// Always the same numbers, so that the plants look the same each time.
pub struct Chance(u32);

impl Chance {
    pub fn new(seed: u32) -> Chance {
        Chance(seed.wrapping_mul(0x9E37_79B9) | 1)
    }

    /// From 0 to 1.
    pub fn part(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1 << 24) as f32
    }

    pub fn between(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.part()
    }
}

pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Where TickLet belongs when nobody moves it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    /// Its middle.
    pub at: V,
    pub size: V,
    /// In the title bar.
    pub seated: bool,
}

impl Place {
    /// From its middle to where a climber holds it.
    fn grip(&self) -> f32 {
        if self.size.x > 1.3 * self.size.y { self.size.x / 2.0 - self.size.y * 0.24 } else { self.size.x * 0.3 }
    }

    /// From its middle to where the climber on this side grows out of the edge. They do not match, as in nature.
    fn root(&self, side: f32) -> f32 {
        self.grip() + if self.seated { 23.0 } else if side < 0.0 { 24.0 } else { 11.0 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Mover {
    /// It is where it belongs.
    Nobody,
    /// The user has it here.
    Hand(V),
    /// It finds its way back by itself.
    Nature,
}

pub struct Garden {
    place: Place,
    /// Whether there is a TickLet that could be held.
    shown: bool,
    at: V,
    speed: V,
    mover: Mover,
    /// The birds have it.
    borne: bool,
    /// The climbers have it, and for how long.
    held: Option<f32>,
    climbers: [Climber; 2],
    /// How far each of them reaches while it draws TickLet back.
    reach: [f32; 2],
    fallen: Vec<Fallen>,
    water: Water,
    animals: Animals,
    season: Season,
    /// How wide everything is.
    width: f32,
    chance: Chance,
    /// Seconds since the start, and since something last moved.
    time: f32,
    calm: f32,
    rest: f32,
}

impl Garden {
    pub fn new(place: Place, shown: bool) -> Garden {
        let climbers = [Climber::new(1, -1.0), Climber::new(5, 1.0)];
        let mut g = Garden {
            place,
            shown,
            at: place.at,
            speed: V::default(),
            mover: Mover::Nobody,
            borne: false,
            held: shown.then_some(9.0),
            climbers,
            reach: [0.0; 2],
            fallen: Vec::new(),
            water: Water::default(),
            animals: Animals::default(),
            season: Season::default(),
            width: 600.0,
            chance: Chance::new(11),
            time: 0.0,
            calm: 9.0,
            rest: 0.0,
        };
        for c in &mut g.climbers {
            c.begin(place.at.x + c.side * place.root(c.side));
        }
        // They hang still from the start.
        for _ in 0..(2.5 / STEP) as u32 {
            g.step();
        }
        g.calm = 0.0;
        g
    }

    // ---- What happens to it ----

    /// TickLet belongs somewhere else, or has another size.
    pub fn set_place(&mut self, place: Place, shown: bool) {
        if (self.place, self.shown) == (place, shown) {
            return;
        }
        let same = self.place.at == place.at && self.place.seated == place.seated;
        (self.place, self.shown) = (place, shown);
        match self.mover {
            _ if !shown => (self.mover, self.at, self.held) = (Mover::Nobody, place.at, None),
            Mover::Nobody if !same => self.mover = Mover::Nature,
            Mover::Nobody => self.at = place.at,
            _ => {}
        }
        if shown && self.held.is_none() && self.at.y <= SHORE {
            self.held = Some(0.0);
        }
        self.wake();
    }

    /// Autumn while the timer is paused.
    pub fn set_paused(&mut self, paused: bool) {
        if self.season.set(paused) {
            self.wake();
        }
    }

    /// Everything as it will be in the end, for those who want no movement.
    pub fn finish_season(&mut self) {
        self.season.finish();
    }

    pub fn set_width(&mut self, width: f32) {
        self.width = width;
    }

    pub fn carry(&mut self, to: V) {
        self.mover = Mover::Hand(to);
        self.wake();
    }

    pub fn let_go(&mut self) {
        if self.shown && self.mover != Mover::Nobody {
            self.mover = Mover::Nature;
            self.speed = self.speed * 0.5;
            self.wake();
        }
    }

    fn wake(&mut self) {
        (self.calm, self.rest) = (0.0, 0.0);
    }

    // ---- What there is to see ----

    /// The middle of TickLet.
    pub fn at(&self) -> V {
        self.at
    }

    /// It moves by itself, so nobody else decides where it is.
    pub fn flies(&self) -> bool {
        self.mover == Mover::Nature
    }

    /// How firmly the climbers have it, from 0 to 1.
    pub fn grasp(&self) -> f32 {
        self.held.map_or(0.0, |age| ((age - 0.12) / (CATCHING - 0.12)).clamp(0.0, 1.0))
    }

    /// How the leaves on TickLet lean.
    pub fn lean(&self) -> f32 {
        (-self.speed.x * 0.0012).clamp(-0.6, 0.6)
    }

    pub fn climbers(&self) -> &[Climber] {
        &self.climbers
    }

    /// Torn pieces, and how much of each can still be seen.
    pub fn fallen(&self) -> impl Iterator<Item = (&Climber, f32)> {
        self.fallen.iter().map(|f| (&f.piece, f.seen()))
    }

    /// From 0 in summer to 1 in autumn.
    pub fn autumn(&self) -> f32 {
        self.season.autumn()
    }

    /// Leaves that come down.
    pub fn litter(&self) -> &[Litter] {
        &self.season.litter
    }

    /// How blue it is, from 0 to 1.
    pub fn depth(&self) -> f32 {
        self.water.depth
    }

    pub fn bubbles(&self) -> &[Bubble] {
        &self.water.bubbles
    }

    pub fn drops(&self) -> &[Drop] {
        &self.water.drops
    }

    pub fn rings(&self) -> &[Ring] {
        &self.water.rings
    }

    /// Those that help it on its way back.
    pub fn animals(&self) -> &[Animal] {
        self.animals.all()
    }

    /// How high the water stands here, against its usual height.
    pub fn wave(&self, x: f32) -> f32 {
        self.water.wave(x, self.time)
    }

    pub fn time(&self) -> f32 {
        self.time
    }

    /// Whether anything still moves. If not, nothing has to be calculated or drawn.
    pub fn is_still(&self) -> bool {
        self.rest > 0.3
    }

    // ---- Time ----

    pub fn pass(&mut self, seconds: f32) {
        let steps = (seconds.clamp(0.0, MOST_AT_ONCE) / STEP).round() as u32;
        for _ in 0..steps {
            self.step();
        }
    }

    /// A light breeze that travels along the plants and calms down.
    fn wind(&self, x: f32) -> f32 {
        let t = self.time;
        let gust = 13.0 * (t * 1.5 - x * 0.011).sin() + 6.0 * (t * 3.7 - x * 0.03).sin();
        gust * (-self.calm / BREEZE).exp()
    }

    fn step(&mut self) {
        self.time += STEP;
        self.calm += STEP;
        let before = self.at;
        self.move_ticklet();
        if matches!(self.mover, Mover::Hand(_)) {
            self.speed = (self.at - before) * (1.0 / STEP);
            if self.speed.len() > 20.0 {
                self.calm = 0.0;
            }
        }
        self.tear_or_catch();
        self.ask_animals();
        self.move_plants();
        self.season.step(STEP, self.time, self.width, &mut self.chance);
        let wet = self.shown && self.at.y > SHORE + 4.0;
        self.water.step(STEP, self.time, wet.then_some((self.at, self.place.size, self.speed)));
        self.notice_rest();
    }

    /// The birds take it where the way is far, and set it down.
    fn lift_or_set_down(&mut self) {
        let far = (self.place.at - self.at).len();
        self.borne = self.mover == Mover::Nature && self.at.y <= SHORE && (self.place.seated || far > if self.borne { NEAR } else { FAR });
    }

    fn move_ticklet(&mut self) {
        self.lift_or_set_down();
        let to = self.place.at;
        match self.mover {
            Mover::Nobody => (self.at, self.speed) = (to, V::default()),
            Mover::Hand(p) => self.at = p,
            Mover::Nature if self.borne => {
                // Up into the title bar it bounces a little in the plants. Home it goes gently, in a bow from above.
                let (often, soft) = if self.place.seated { (1.05, 0.6) } else { (0.62, 0.95) };
                let w = std::f32::consts::TAU * often;
                let bow = if self.place.seated { 0.0 } else { ((to - self.at).len() * 0.16).min(26.0) };
                let pull = (to - v(0.0, bow) - self.at) * (w * w) - self.speed * (2.0 * soft * w);
                self.speed = self.speed + pull * STEP;
                self.at = self.at + self.speed * STEP;
            }
            Mover::Nature if self.held.is_none() || self.at.y > SHORE + 4.0 => {
                // It floats up, and sways on its way.
                let up = v((to.x - self.at.x) * 3.2 + 34.0 * (self.time * 2.4).sin(), -430.0);
                let drag = v(self.speed.x * 2.6, self.speed.y * 3.6);
                self.speed = self.speed + (up - drag) * STEP;
                self.at = self.at + self.speed * STEP;
            }
            Mover::Nature => self.swing(),
        }
    }

    /// A weight on two stems, which draw themselves in again.
    fn swing(&mut self) {
        let (was, grip, top) = (self.at, self.place.grip(), self.place.size.y / 2.0);
        let push = v(self.wind(self.at.x) * 0.25, WEIGHT);
        self.speed = self.speed * (1.0 - 1.4 * STEP) + push * STEP;
        self.at = self.at + self.speed * STEP;
        for _ in 0..4 {
            for (c, reach) in self.climbers.iter().zip(self.reach) {
                let d = self.at + v(c.side * grip, -top) - c.root();
                if d.len() > reach {
                    self.at = self.at - d * ((d.len() - reach) / d.len() * 0.75);
                }
            }
        }
        // Near the end it comes to rest exactly where it belongs.
        let home = self.place.at - self.at;
        if home.len() < 5.0 {
            self.at = self.at + home * (2.5 * STEP);
        }
        self.speed = (self.at - was) * (1.0 / STEP);
    }

    fn tear_or_catch(&mut self) {
        if let Some(age) = &mut self.held {
            *age += STEP;
        }
        if self.held.is_some() && self.at.y > SHORE + 3.0 {
            self.held = None;
            for c in &mut self.climbers {
                self.fallen.push(Fallen::tear(c));
            }
            self.water.splash(self.at, self.place.size, self.time, true);
        } else if self.shown && self.held.is_none() && self.at.y < SHORE - 1.0 {
            self.held = Some(0.0);
            self.water.splash(self.at, self.place.size, self.time, false);
            let (grip, top) = (self.place.grip(), self.place.size.y / 2.0);
            let homes = [-1.0, 1.0].map(|side| self.home_reach(side));
            for ((c, reach), home) in self.climbers.iter().zip(&mut self.reach).zip(homes) {
                *reach = (self.at + v(c.side * grip, -top) - c.root()).len().max(home);
            }
        }
    }

    fn ask_animals(&mut self) {
        let far = (self.place.at - self.at).len();
        if self.mover != Mover::Nature || !self.shown {
            self.animals.leave();
        } else if self.held.is_none() && self.at.y > SHORE + 14.0 {
            self.animals.call(Species::Fish, self.at, &mut self.chance);
        } else if self.borne && far > 40.0 {
            self.animals.call(Species::Bird, self.at, &mut self.chance);
        } else if self.at.y <= SHORE + 14.0 && (!self.borne || far < 5.0) {
            self.animals.leave();
        }
        self.animals.step(STEP, (self.at, self.place.size, self.speed), self.time);
    }

    /// How long a climber is, straight, from its root to a TickLet at its place.
    fn home_reach(&self, side: f32) -> f32 {
        let p = &self.place;
        (p.root(side) - p.grip()).hypot(p.at.y - p.size.y / 2.0 - climber::ROOT)
    }

    fn move_plants(&mut self) {
        let (place, at) = (self.place, self.at);
        let homes = [-1.0, 1.0].map(|side| self.home_reach(side));
        let free = self.mover == Mover::Nature && !self.borne;
        let wind = |x: f32, me: &Garden| me.wind(x);
        let gusts = [wind(at.x - 60.0, self), wind(at.x + 60.0, self)];
        for (i, c) in self.climbers.iter_mut().enumerate() {
            c.glide_to(place.at.x + c.side * place.root(c.side), STEP);
            let grip = at + v(c.side * place.grip(), -place.size.y / 2.0);
            match self.held {
                Some(age) => {
                    let (far, home) = ((grip - c.root()).len(), homes[i]);
                    let reach = &mut self.reach[i];
                    *reach = if free { home.max(*reach - ((*reach - home) * 2.2 + 6.0) * STEP) } else { far };
                    let hangs: f32 = if place.seated { 40.0 } else { 54.0 };
                    let long = if free { *reach } else { far };
                    c.hold(grip, ease(age / (CATCHING * 0.8)), hangs.max(long * 1.06), STEP);
                }
                None => c.dangle(STEP),
            }
            c.step(STEP, self.time, gusts[i]);
        }
        for f in &mut self.fallen {
            f.step(STEP, self.time);
        }
        self.fallen.retain(|f| f.seen() > 0.0);
    }

    fn notice_rest(&mut self) {
        if self.mover == Mover::Nature && self.held.is_some_and(|a| a > CATCHING) && self.speed.len() < 5.0 && (self.at - self.place.at).len() < 0.6 {
            self.mover = Mover::Nobody;
        }
        let quiet = self.mover == Mover::Nobody
            && self.calm > 3.0 * BREEZE
            && self.fallen.is_empty()
            && self.animals.all().is_empty()
            && self.water.is_still()
            && self.season.is_still()
            && self.climbers.iter().all(Climber::is_still);
        // A hand that holds it still needs no drawing either, once the rest has settled.
        let waits = matches!(self.mover, Mover::Hand(_)) && self.calm > 3.0 * BREEZE && self.season.is_still() && self.fallen.is_empty() && self.animals.all().is_empty() && self.water.bubbles.is_empty() && self.water.is_steady();
        self.rest = if quiet || waits { self.rest + STEP } else { 0.0 };
    }
}

#[cfg(test)]
mod tests;
