//! What a small message says, beside TickLet and in the pill.

use crate::alerts::Alert;

/// What the user chose in a message. The numbers are those that its windows and Windows itself use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    /// The quiet one, which in a countdown says no.
    First,
    Main,
    Third,
}

impl Button {
    /// Nothing if it was only closed.
    pub fn at(n: i32) -> Option<Button> {
        match n {
            0 => Some(Button::First),
            1 => Some(Button::Main),
            3 => Some(Button::Third),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sign {
    Timer,
    Clock,
    Heart,
    Target,
    Moon,
    Warning,
    Globe,
    Down,
    Call,
}

/// The colour of its sign.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mood {
    Good,
    Warn,
    Bad,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Brief {
    pub sign: Sign,
    pub mood: Mood,
    pub line: String,
    /// A second, quieter line. It may be empty.
    pub more: String,
}

impl Brief {
    pub fn new(alert: Alert, line: impl Into<String>, more: impl Into<String>) -> Self {
        let (sign, mood) = match alert {
            Alert::TimeUp => (Sign::Timer, Mood::Bad),
            Alert::Interval => (Sign::Timer, Mood::Good),
            Alert::Break => (Sign::Heart, Mood::Good),
            Alert::Spent => (Sign::Clock, Mood::Good),
            Alert::Limit => (Sign::Clock, Mood::Warn),
            Alert::Focus => (Sign::Target, Mood::Warn),
            Alert::Bedtime => (Sign::Moon, Mood::Warn),
            Alert::Failure => (Sign::Warning, Mood::Bad),
            Alert::Browser => (Sign::Globe, Mood::Warn),
            Alert::Update => (Sign::Down, Mood::Good),
        };
        Brief { sign, mood, line: line.into(), more: more.into() }
    }

    pub fn good(self) -> Self {
        Brief { mood: Mood::Good, ..self }
    }

    /// Both lines as one, for a list.
    pub fn in_one(&self) -> String {
        if self.more.is_empty() { self.line.clone() } else { format!("{} · {}", self.line, self.more) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_line_or_two() {
        assert_eq!(Brief::new(Alert::Spent, "A", "").in_one(), "A");
        assert_eq!(Brief::new(Alert::Limit, "A", "B").in_one(), "A · B");
        assert_eq!((Brief::new(Alert::Focus, "", "").mood, Brief::new(Alert::Focus, "", "").good().mood), (Mood::Warn, Mood::Good));
    }
}
