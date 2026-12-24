//! CountLet's own sounds. Each is worked out when it is needed, so there are no files and nobody else's recordings.

use crate::wave::Wave;
use std::f32::consts::TAU;

const RATE: u32 = 44_100;
/// The loudest place of each sound. Soft beside most other sounds of a computer.
const PEAK: f32 = 0.42 * i16::MAX as f32;
/// A sound that begins too suddenly clicks.
const ATTACK: f32 = 0.004;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    SoftChime,
    CalmBell,
    TwoNotes,
    Marimba,
    SingingBowl,
    NightBell,
    Tick,
    Digital,
    Wood,
    Rise,
}

/// What a struck thing sounds like: its overtones as (times the note, loudness, how long it lasts against the note).
type Body = &'static [(f32, f32, f32)];
const CHIME: Body = &[(1.0, 1.0, 1.0), (2.0, 0.28, 0.6), (3.01, 0.1, 0.35)];
const BELL: Body = &[(0.5, 0.35, 1.2), (1.0, 1.0, 1.0), (1.19, 0.3, 0.8), (2.0, 0.45, 0.6), (2.74, 0.2, 0.4), (4.07, 0.08, 0.25)];
const BAR: Body = &[(1.0, 1.0, 1.0), (3.93, 0.3, 0.3), (9.2, 0.07, 0.12)];
const BOWL: Body = &[(1.0, 1.0, 1.0), (1.006, 0.7, 1.0), (2.71, 0.32, 0.7), (2.73, 0.2, 0.7), (5.15, 0.1, 0.4)];
const BLOCK: Body = &[(1.0, 1.0, 1.0), (1.47, 0.5, 0.7), (2.6, 0.25, 0.4)];
const BEEP: Body = &[(1.0, 1.0, 1.0), (3.0, 0.16, 1.0)];
const SMOOTH: Body = &[(1.0, 1.0, 1.0), (2.0, 0.12, 0.7)];

/// One strike: when, its note in hertz, how loud, and after how long it is almost gone.
type Strike = (f32, f32, f32, f32);

impl Tone {
    pub const ALL: [Tone; 10] = [
        Tone::SoftChime,
        Tone::CalmBell,
        Tone::TwoNotes,
        Tone::Marimba,
        Tone::SingingBowl,
        Tone::NightBell,
        Tone::Tick,
        Tone::Digital,
        Tone::Wood,
        Tone::Rise,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Tone::SoftChime => "Soft chime",
            Tone::CalmBell => "Calm bell",
            Tone::TwoNotes => "Two notes",
            Tone::Marimba => "Marimba",
            Tone::SingingBowl => "Singing bowl",
            Tone::NightBell => "Night bell",
            Tone::Tick => "Tick",
            Tone::Digital => "Digital",
            Tone::Wood => "Wood",
            Tone::Rise => "Rise",
        }
    }

    /// How the settings call it. No file can have such a name.
    pub fn id(self) -> &'static str {
        match self {
            Tone::SoftChime => "<soft chime>",
            Tone::CalmBell => "<calm bell>",
            Tone::TwoNotes => "<two notes>",
            Tone::Marimba => "<marimba>",
            Tone::SingingBowl => "<singing bowl>",
            Tone::NightBell => "<night bell>",
            Tone::Tick => "<tick>",
            Tone::Digital => "<digital>",
            Tone::Wood => "<wood>",
            Tone::Rise => "<rise>",
        }
    }

    pub fn find(id: &str) -> Option<Tone> {
        Tone::ALL.into_iter().find(|t| t.id() == id)
    }

    fn plan(self) -> (Body, &'static [Strike]) {
        match self {
            Tone::SoftChime => (CHIME, &[(0.0, 659.3, 0.8, 1.2), (0.2, 784.0, 0.9, 1.2), (0.42, 1046.5, 1.0, 1.4)]),
            Tone::CalmBell => (BELL, &[(0.0, 523.3, 1.0, 2.6)]),
            Tone::TwoNotes => (CHIME, &[(0.0, 880.0, 1.0, 0.8), (0.24, 659.3, 0.9, 1.1)]),
            Tone::Marimba => (BAR, &[(0.0, 523.3, 0.9, 0.5), (0.14, 659.3, 0.9, 0.5), (0.28, 784.0, 0.9, 0.5), (0.46, 1046.5, 1.0, 0.8)]),
            Tone::SingingBowl => (BOWL, &[(0.0, 293.7, 1.0, 3.6)]),
            Tone::NightBell => (BELL, &[(0.0, 392.0, 0.9, 1.8), (0.62, 329.6, 1.0, 2.2)]),
            Tone::Tick => (BLOCK, &[(0.0, 1900.0, 1.0, 0.06), (0.16, 1500.0, 0.8, 0.07)]),
            Tone::Digital => (BEEP, &[(0.0, 1046.5, 1.0, 0.0), (0.16, 1046.5, 1.0, 0.0), (0.5, 1046.5, 1.0, 0.0), (0.66, 1046.5, 1.0, 0.0)]),
            Tone::Wood => (BLOCK, &[(0.0, 740.0, 1.0, 0.16), (0.2, 740.0, 0.8, 0.16), (0.4, 988.0, 1.0, 0.2)]),
            Tone::Rise => (SMOOTH, &[(0.0, 440.0, 0.5, 0.7), (0.2, 554.4, 0.65, 0.7), (0.4, 659.3, 0.8, 0.7), (0.6, 880.0, 1.0, 1.3)]),
        }
    }

    pub fn wave(self) -> Wave {
        let (body, strikes) = self.plan();
        let end = strikes.iter().map(|(at, _, _, lasts)| at + longest(*lasts)).fold(0.0, f32::max);
        let mut all = vec![0.0f32; (end * RATE as f32) as usize];
        for (at, note, loud, lasts) in strikes {
            let first = (at * RATE as f32) as usize;
            for (times, part, stays) in body {
                let turn = TAU * note * times / RATE as f32;
                let whole = longest(*lasts);
                for (i, s) in all[first..].iter_mut().enumerate().take((whole * RATE as f32) as usize) {
                    let t = i as f32 / RATE as f32;
                    // Nearly all is gone at the end, and the rest leaves evenly, so that nothing clicks.
                    let left = if *lasts > 0.0 { (-6.0 * t / (lasts * stays)).exp() } else { 1.0 };
                    let edges = (t / ATTACK).min((whole - t) / ATTACK).clamp(0.0, 1.0);
                    *s += (turn * i as f32).sin() * loud * part * left * edges;
                }
            }
        }
        let peak = all.iter().fold(0.001f32, |m, s| m.max(s.abs()));
        Wave { rate: RATE, channels: 1, samples: all.into_iter().map(|s| (s / peak * PEAK) as i16).collect() }
    }
}

/// A beep does not fade, it ends.
fn longest(lasts: f32) -> f32 {
    if lasts > 0.0 { lasts } else { 0.09 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::HashSet, time::Duration};

    #[test]
    fn each_sound_is_soft_short_and_begins_and_ends_without_a_click() {
        for t in Tone::ALL {
            let w = t.wave();
            let peak = w.samples.iter().map(|s| s.unsigned_abs()).max().unwrap();
            assert!((13_000..14_000).contains(&peak), "{t:?}: {peak}");
            let long = w.length();
            assert!(long > Duration::from_millis(150) && long < Duration::from_secs(4), "{t:?}: {long:?}");
            let step = |s: &[i16]| s.windows(2).map(|p| p[0].abs_diff(p[1])).max().unwrap();
            assert!(step(&w.samples[..8]) < 1500, "{t:?}");
            assert!(w.samples.last().unwrap().unsigned_abs() < 300, "{t:?}: {:?}", w.samples.last());
        }
    }

    #[test]
    fn they_are_all_different_and_can_be_found() {
        let of = |f: fn(Tone) -> &'static str| Tone::ALL.map(f).into_iter().collect::<HashSet<_>>().len();
        assert_eq!((of(Tone::name), of(Tone::id)), (10, 10));
        assert_eq!(Tone::ALL.map(|t| t.wave().samples).into_iter().collect::<HashSet<_>>().len(), 10);
        assert!(Tone::ALL.into_iter().all(|t| Tone::find(t.id()) == Some(t) && t.id().contains('<')));
        assert_eq!((Tone::find("<own>"), Tone::find("")), (None, None));
    }
}
