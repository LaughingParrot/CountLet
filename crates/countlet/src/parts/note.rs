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

/// The buttons come last. An empty one is left out.
pub fn text(b: &Brief, [first, second]: [&str; 2]) -> NoteText {
    NoteText {
        sign: b.sign.into(),
        mood: match b.mood {
            Mood::Good => 0,
            Mood::Warn => 1,
            Mood::Bad => 2,
        },
        line: b.line.as_str().into(),
        more: b.more.as_str().into(),
        first: first.into(),
        second: second.into(),
    }
}
