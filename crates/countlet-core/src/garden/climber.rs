//! A stem that bends but does not fold, with leaves that each move in their own time.

use super::{ease, v, Chance, SHORE, V, WEIGHT};

/// It grows out of the edge, a little above what can be seen.
pub const ROOT: f32 = -4.0;
const POINTS: usize = 13;
const ROUNDS: usize = 7;
/// So many leaves are enough for the longest stem that the window allows.
const LONGEST: f32 = 900.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Heart,
    Ivy,
    Herb,
}

#[derive(Debug, Clone)]
pub struct Leaf {
    /// From the lower end of the stem.
    pub along: f32,
    /// -1 or 1.
    pub side: f32,
    pub size: f32,
    pub kind: Kind,
    /// Which of the drawings of this kind it is.
    pub pick: usize,
    /// How it grows: turned in the plane, and out of it.
    pub turn: f32,
    pub tilt: f32,
    /// In front of the stem.
    pub front: bool,
    pub flower: bool,
    pub tendril: bool,
    /// How it moves now, in the same two ways.
    pub swing: f32,
    pub sway: f32,
    swing_speed: f32,
    sway_speed: f32,
    /// How quick it is, and when it began.
    pace: f32,
    phase: f32,
}

#[derive(Debug, Clone)]
pub struct Climber {
    /// On which side of TickLet, -1 or 1.
    pub side: f32,
    root: f32,
    /// How long the stem is now.
    pub length: f32,
    points: [V; POINTS],
    before: [V; POINTS],
    /// The lower end is fixed here.
    held: Option<V>,
    pub leaves: Vec<Leaf>,
}

fn grow(c: &mut Chance, at: f32) -> Leaf {
    let young = c.part() < 0.16;
    // Many small and medium leaves, and a few large ones.
    let size = if young { c.between(5.5, 8.5) } else { 8.0 + 9.0 * c.part().powf(1.7) };
    let kind = match c.part() {
        p if p < 0.62 => Kind::Heart,
        p if p < 0.88 => Kind::Ivy,
        _ => Kind::Herb,
    };
    Leaf {
        along: at,
        side: 1.0,
        size,
        kind,
        pick: if young { 3 + (c.part() * 2.0) as usize } else { (c.part() * 3.0) as usize },
        turn: c.between(-0.55, 0.55),
        tilt: c.between(-0.7, 0.7),
        front: c.part() < 0.55,
        flower: c.part() < 0.13,
        tendril: c.part() < 0.2,
        swing: 0.0,
        sway: 0.0,
        swing_speed: 0.0,
        sway_speed: 0.0,
        pace: c.between(5.0, 8.5) * (12.0 / size).sqrt(),
        phase: c.between(0.0, 6.0),
    }
}

impl Climber {
    pub fn new(seed: u32, side: f32) -> Climber {
        let mut c = Chance::new(seed);
        let (mut leaves, mut at, mut left) = (Vec::new(), 1.0, false);
        while at < LONGEST {
            let mut l = grow(&mut c, at);
            // Mostly in turn, but not like a string of beads.
            left = if c.part() < 0.85 { !left } else { left };
            l.side = if left { -1.0 } else { 1.0 };
            leaves.push(l);
            at += if c.part() < 0.2 { c.between(2.0, 4.0) } else { c.between(5.5, 11.5) };
        }
        let points = [V::default(); POINTS];
        Climber { side, root: 0.0, length: 50.0, points, before: points, held: None, leaves }
    }

    pub fn begin(&mut self, root: f32) {
        self.root = root;
        self.points = std::array::from_fn(|i| v(root, ROOT + self.length * i as f32 / (POINTS - 1) as f32));
        self.before = self.points;
    }

    pub fn root(&self) -> V {
        v(self.root, ROOT)
    }

    /// Along the edge to where it is needed.
    pub fn glide_to(&mut self, x: f32, dt: f32) {
        self.root += (x - self.root) * (12.0 * dt).min(1.0);
    }

    /// Its end goes to `grip`, `part` of the way, and it becomes as long as it has to be.
    pub fn hold(&mut self, grip: V, part: f32, length: f32, dt: f32) {
        let end = self.points[POINTS - 1].towards(grip, part);
        let quick = if length > self.length { 30.0 } else { 7.0 };
        self.length += (length - self.length) * (quick * dt).min(1.0);
        self.length = self.length.max((end - self.root()).len() * 1.003);
        self.held = Some(end);
    }

    /// Nothing is there to hold.
    pub fn dangle(&mut self, dt: f32) {
        self.held = None;
        self.length += (38.0 - self.length) * (1.2 * dt);
    }

    pub fn step(&mut self, dt: f32, time: f32, gust: f32) {
        for (p, old) in self.points.iter_mut().zip(&mut self.before) {
            let moved = *p - *old;
            *old = *p;
            let air = v((gust - moved.x / dt) * 1.1, WEIGHT);
            *p = *p + moved * 0.9955 + air * (dt * dt);
        }
        self.keep_together();
        let speeds: [V; POINTS] = std::array::from_fn(|i| (self.points[i] - self.before[i]) * (1.0 / dt));
        let reach = self.length + 8.0;
        for l in self.leaves.iter_mut().take_while(|l| l.along <= reach) {
            let i = ((1.0 - l.along / self.length).clamp(0.0, 1.0) * (POINTS - 1) as f32).round() as usize;
            l.step(dt, time, gust, speeds[i]);
        }
    }

    fn keep_together(&mut self) {
        let (root, part) = (self.root(), self.length / (POINTS - 1) as f32);
        for _ in 0..ROUNDS {
            // It is stiff: each point wants to be between its neighbours.
            for i in 1..POINTS - 1 {
                let push = (self.points[i - 1].towards(self.points[i + 1], 0.5) - self.points[i]) * 0.12;
                self.points[i] = self.points[i] + push;
                self.points[i - 1] = self.points[i - 1] - push * 0.5;
                self.points[i + 1] = self.points[i + 1] - push * 0.5;
            }
            self.points[0] = root;
            if let Some(end) = self.held {
                self.points[POINTS - 1] = end;
            }
            pull(&mut self.points, part);
        }
        self.points[0] = root;
        if let Some(end) = self.held {
            self.points[POINTS - 1] = end;
        }
    }

    pub fn is_still(&self) -> bool {
        let slow = |(a, b): (&V, &V)| (*a - *b).len() < 0.012;
        self.points.iter().zip(&self.before).all(slow)
    }

    /// The stem as a smooth line from its root to its end.
    pub fn line(&self) -> Vec<V> {
        const PARTS: usize = 6;
        let p = &self.points;
        let at = |i: isize| match i {
            -1 => p[0] * 2.0 - p[1],
            i if i as usize >= POINTS => p[POINTS - 1] * 2.0 - p[POINTS - 2],
            i => p[i as usize],
        };
        let mut line = Vec::with_capacity((POINTS - 1) * PARTS + 1);
        for i in 0..POINTS as isize - 1 {
            let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
            for k in 0..PARTS {
                let t = k as f32 / PARTS as f32;
                let q = b * 2.0 + (c - a) * t + (a * 2.0 - b * 5.0 + c * 4.0 - d) * (t * t) + (b * 3.0 - a - c * 3.0 + d) * (t * t * t);
                line.push(q * 0.5);
            }
        }
        line.push(p[POINTS - 1]);
        line
    }
}

/// Moves neighbours to their right distance, from both ends in turn.
fn pull(points: &mut [V], part: f32) {
    let mut one = |i: usize| {
        let d = points[i + 1] - points[i];
        let far = d.len().max(1e-6);
        let k = d * ((far - part) / far * 0.5);
        points[i] = points[i] + k;
        points[i + 1] = points[i + 1] - k;
    };
    (0..POINTS - 1).for_each(&mut one);
    (0..POINTS - 1).rev().for_each(&mut one);
}

impl Leaf {
    /// It hangs on a thin stalk, behind its stem in every movement, a large one more slowly.
    fn step(&mut self, dt: f32, time: f32, gust: f32, stem: V) {
        let w = std::f32::consts::TAU * self.pace * 0.42;
        let (x, y) = (gust - stem.x, -stem.y);
        let wanted = x * 0.0032 - y * 0.0022 * self.side;
        self.swing_speed += ((wanted - self.swing) * w * w - self.swing_speed * w * 0.42) * dt;
        self.swing = (self.swing + self.swing_speed * dt).clamp(-1.2, 1.2);
        let flutter = 0.1 * (time * self.pace * 1.7 + self.phase).sin() * gust.abs() / 20.0;
        let wanted = x * 0.003 * self.side + y * 0.0024 + flutter;
        self.sway_speed += ((wanted - self.sway) * w * w * 1.7 - self.sway_speed * w * 0.36) * dt;
        self.sway = (self.sway + self.sway_speed * dt).clamp(-1.1, 1.1);
    }
}

/// The lower piece of a torn climber. It falls and then sinks slowly.
pub struct Fallen {
    pub piece: Climber,
    speeds: [V; POINTS],
    part: f32,
    age: f32,
}

impl Fallen {
    const LASTS: f32 = 3.2;

    /// Takes the lower part of the climber away. What is left springs back.
    pub fn tear(c: &mut Climber) -> Fallen {
        const KEPT: f32 = 0.42;
        let line = c.line();
        let last = (line.len() - 1) as f32;
        let pick = |from: f32, to: f32| -> [V; POINTS] {
            std::array::from_fn(|i| line[((from + (to - from) * i as f32 / (POINTS - 1) as f32) * last).round() as usize])
        };
        let mut piece = c.clone();
        piece.points = pick(KEPT, 1.0);
        piece.length = (c.length * (1.0 - KEPT)).min(90.0);
        piece.held = None;
        c.points = pick(0.0, KEPT);
        c.before = c.points.map(|p| p + v(c.side * 0.9, 0.7));
        c.before[0] = c.points[0];
        c.length *= KEPT;
        c.held = None;
        // The leaves that are left are those further up.
        let speeds = std::array::from_fn(|i| v(c.side * (i as f32 * 2.0 - 8.0), 40.0));
        Fallen { part: piece.length / (POINTS - 1) as f32, piece, speeds, age: 0.0 }
    }

    /// How much of it can be seen, from 0 to 1.
    pub fn seen(&self) -> f32 {
        ease((Self::LASTS - self.age) / 1.5)
    }

    pub fn step(&mut self, dt: f32, time: f32) {
        self.age += dt;
        let old = self.piece.points;
        for (p, s) in self.piece.points.iter_mut().zip(&mut self.speeds) {
            let wet = p.y > SHORE;
            let (pull, drag) = if wet { (v(26.0 * (time * 2.0 + p.y * 0.05).sin(), 55.0), 4.2) } else { (v(0.0, WEIGHT), 0.3) };
            *s = *s + (pull - *s * drag) * dt;
            *p = *p + *s * dt;
        }
        for _ in 0..3 {
            pull(&mut self.piece.points, self.part);
        }
        for (s, (new, old)) in self.speeds.iter_mut().zip(self.piece.points.iter().zip(old)) {
            *s = (*new - old) * (1.0 / dt);
        }
        for l in &mut self.piece.leaves {
            l.swing = 0.35 * (time * 1.7 + l.phase * 2.0).sin();
            l.sway = 0.7 * (time * 2.3 + l.phase).sin();
        }
    }
}
