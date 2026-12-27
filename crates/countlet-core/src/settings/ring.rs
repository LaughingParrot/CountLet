//! How the ring of the disc is drawn, and its colours while the time runs out.

use serde::{Deserialize, Serialize};

pub type Colour = [u8; 3];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Design {
    #[default]
    Standard,
    Comet,
    Ticks,
    Water,
    Orbit,
    /// A second, thin ring for the seconds.
    Seconds,
    Aurora,
    Slice,
    Ripple,
    /// All colours of the rainbow, in place of the stages.
    Rainbow,
}

impl Design {
    /// In the order of the list in the settings.
    pub const ALL: [Design; 10] = [
        Design::Standard,
        Design::Comet,
        Design::Ticks,
        Design::Water,
        Design::Orbit,
        Design::Seconds,
        Design::Aurora,
        Design::Slice,
        Design::Ripple,
        Design::Rainbow,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Design::Standard => "Default",
            Design::Comet => "Comet",
            Design::Ticks => "Ticks",
            Design::Water => "Water",
            Design::Orbit => "Orbit",
            Design::Seconds => "Seconds",
            Design::Aurora => "Aurora",
            Design::Slice => "Slice",
            Design::Ripple => "Ripple",
            Design::Rainbow => "Rainbow",
        }
    }
}

/// Four colours, one after the other. A stage lasts until so many percent of the time are left, the last one to the end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stages {
    pub colours: [Colour; 4],
    pub until: [u8; 3],
}

const EVEN: [u8; 3] = [50, 25, 10];

impl Stages {
    pub const OFFERED: [(&'static str, Stages); 4] = [
        ("Traffic light", Stages { colours: [[0x10, 0xb9, 0x81], [0xea, 0xaa, 0x14], [0xf4, 0x7a, 0x30], [0xf4, 0x3f, 0x5e]], until: EVEN }),
        ("Ocean", Stages { colours: [[0x22, 0xc7, 0xe8], [0x3b, 0x92, 0xf6], [0x7c, 0x6c, 0xf2], [0xd0, 0x5c, 0xe3]], until: EVEN }),
        ("Sunset", Stages { colours: [[0xf6, 0xc3, 0x44], [0xf5, 0x8a, 0x42], [0xee, 0x5a, 0x6f], [0xa8, 0x5c, 0xe8]], until: EVEN }),
        ("Calm", Stages { colours: [[0x5f, 0xb8, 0xa5], [0x6f, 0xa3, 0xc8], [0x93, 0x8f, 0xc4], [0xc0, 0x86, 0xa8]], until: EVEN }),
    ];

    /// Each stage ends below the one before it, and all of them can be seen.
    pub fn repaired(self) -> Stages {
        let [a, b, c] = self.until;
        let a = a.clamp(3, 99);
        let b = b.clamp(2, a - 1);
        Stages { until: [a, b, c.clamp(1, b - 1)], ..self }
    }

    /// Changes where one stage ends. The others make room for it.
    pub fn with_end(self, stage: usize, percent: u8) -> Stages {
        let mut until = self.until;
        let Some(end) = until.get_mut(stage) else { return self };
        *end = percent.clamp(3 - stage as u8, 99 - stage as u8);
        for i in (0..stage).rev() {
            until[i] = until[i].max(until[i + 1] + 1);
        }
        for i in stage + 1..until.len() {
            until[i] = until[i].min(until[i - 1] - 1);
        }
        Stages { until, ..self }
    }

    pub fn offered(self) -> Option<usize> {
        Self::OFFERED.iter().position(|(_, s)| *s == self)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ring {
    pub design: Design,
    /// Nothing is the default: green, and red at the very end.
    pub stages: Option<Stages>,
}

impl Ring {
    pub fn repair(&mut self) {
        self.stages = self.stages.map(Stages::repaired);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stages_never_overlap() {
        let ends = |until| Stages { until, ..Stages::OFFERED[0].1 };
        for (given, kept) in [([50, 25, 10], [50, 25, 10]), ([0, 0, 0], [3, 2, 1]), ([255, 255, 255], [99, 98, 97]), ([10, 50, 60], [10, 9, 8])] {
            assert_eq!(ends(given).repaired().until, kept);
        }
        for (stage, percent, kept) in [(0, 20, [20, 19, 10]), (0, 5, [5, 4, 3]), (2, 60, [62, 61, 60]), (1, 0, [50, 2, 1]), (2, 0, [50, 25, 1]), (0, 255, [99, 25, 10]), (9, 5, [50, 25, 10])] {
            let new = ends([50, 25, 10]).with_end(stage, percent);
            assert_eq!(new.until, kept, "{stage} {percent}");
            assert_eq!(new, new.repaired());
        }
    }

    #[test]
    fn the_offered_ones_are_as_they_should_be() {
        for (i, (_, s)) in Stages::OFFERED.into_iter().enumerate() {
            assert_eq!((s.repaired(), s.offered()), (s, Some(i)));
        }
        assert_eq!(Design::ALL.map(|d| d as usize), std::array::from_fn(|i| i));
    }
}
