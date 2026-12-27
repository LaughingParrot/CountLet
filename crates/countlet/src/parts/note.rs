//! What a small message says, for the windows that show it.

use crate::{NoteSign, NoteText};
use countlet_core::note::{Brief, Mood, Sign};

impl From<Sign> for NoteSign {
    fn from(s: Sign) -> Self {
        match s {
            Sign::Timer => NoteSign::Timer,
            Sign::Clock => NoteSign::Clock,
            Sign::Heart => NoteSign::Heart,
            Sign::Target => NoteSign::Target,
            Sign::Moon => NoteSign::Moon,
            Sign::Warning => NoteSign::Warning,
            Sign::Globe => NoteSign::Globe,
            Sign::Down => NoteSign::Down,
            Sign::Call => NoteSign::Call,
        }
    }
}

/// How far a countdown is: its text such as "0:20", and what is left of it from 1 to 0.
#[derive(Debug, Clone, PartialEq)]
pub struct Left {
    pub text: String,
    pub part: f32,
}

/// The buttons come last. An empty one is left out. In a countdown the first one says no and runs down.
pub fn text(b: &Brief, [first, second, third]: [&str; 3], left: Option<&Left>) -> NoteText {
    NoteText {
        sign: b.sign.into(),
        mood: match b.mood {
            Mood::Good => 0,
            Mood::Warn => 1,
            Mood::Bad => 2,
        },
        line: left.map_or_else(|| b.line.clone(), |l| format!("{} {}", b.line, l.text)).into(),
        more: b.more.as_str().into(),
        first: first.into(),
        second: second.into(),
        third: third.into(),
        left: left.map_or(-1.0, |l| l.part),
    }
}
