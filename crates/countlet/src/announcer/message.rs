//! What there is to say, and a message on its way to the user.

use crate::{parts::note, win::clock, NoteText};
use countlet_core::{
    alerts::{Alert, Way},
    countdown::Countdown,
    note::{Brief, Button},
};
use std::{
    cell::Cell,
    hash::{DefaultHasher, Hash, Hasher},
    rc::Rc,
};
use windows::Win32::Foundation::HWND;

/// Nothing if the user only closed it.
pub(super) type Answered = Rc<dyn Fn(Option<Button>)>;

/// What there is to say.
#[derive(Debug, Clone)]
pub struct Telling {
    pub alert: Alert,
    pub title: String,
    pub text: String,
    /// The same for TickLet and the pill.
    pub brief: Brief,
    /// The buttons. An empty one is left out. Without any there is nothing to answer.
    pub first: String,
    pub main: String,
    pub third: String,
    /// The app or website it is about, if there can be several. A newer message about the same one replaces it.
    pub subject: String,
}

impl Telling {
    pub fn new(alert: Alert, [title, text]: [String; 2], [first, main]: [impl Into<String>; 2]) -> Self {
        let brief = Brief::new(alert, title.as_str(), "");
        Telling { alert, title, text, brief, first: first.into(), main: main.into(), third: String::new(), subject: String::new() }
    }

    pub fn with_brief(self, brief: Brief) -> Self {
        Telling { brief, ..self }
    }

    pub fn with_third(self, third: &str) -> Self {
        Telling { third: third.into(), ..self }
    }

    pub fn about(self, subject: &str) -> Self {
        Telling { subject: subject.into(), ..self }
    }

    pub fn asks(&self) -> bool {
        !(self.first.is_empty() && self.main.is_empty())
    }

    /// The name of its note in Windows. It says nothing about the app.
    pub fn tag(&self) -> String {
        if self.subject.is_empty() {
            return self.alert.tag().into();
        }
        let mut h = DefaultHasher::new();
        self.subject.hash(&mut h);
        format!("{}-{:x}", self.alert.tag(), h.finish())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum About {
    This(Alert, String),
    /// Something that only shows what an alert looks like.
    Example,
}

/// A message on its way, until it is answered or forgotten.
pub(super) struct Message {
    pub telling: Telling,
    pub over: Option<HWND>,
    pub then: Answered,
    /// It can be heard when it comes, once.
    pub loud: Cell<bool>,
    /// It belongs to an alert that the user may turn off.
    pub wanted: bool,
    /// Nothing has really happened.
    pub example: bool,
    /// How it appears, if that is not what the user has chosen.
    pub way: Cell<Option<Way>>,
    /// It has a time of its own.
    pub timed: bool,
    /// Something begins at its end. The first button says no.
    pub counts: Option<Countdown>,
    /// What to say in the list of Windows instead, if nobody has seen it.
    pub missed: Option<[String; 2]>,
    /// Its place in the list of TickLet.
    pub kept: Cell<Option<u32>>,
    pub done: Cell<bool>,
}

impl Message {
    pub fn new(telling: Telling, then: Answered) -> Self {
        Message {
            telling,
            over: None,
            then,
            loud: Cell::default(),
            wanted: false,
            example: false,
            way: Cell::default(),
            timed: false,
            counts: None,
            missed: None,
            kept: Cell::default(),
            done: Cell::default(),
        }
    }

    pub fn about(&self) -> About {
        if self.example { About::Example } else { About::This(self.telling.alert, self.telling.subject.clone()) }
    }

    /// The name of its note in Windows. One that is only an example never takes the place of a real one.
    pub fn tag(&self) -> String {
        if self.example { "example".into() } else { self.telling.tag() }
    }

    pub fn left(&self, still: bool) -> Option<note::Left> {
        let (c, now) = (self.counts?, clock::now());
        Some(note::Left { text: c.text(now), part: c.part(now, still) })
    }

    pub fn note(&self, still: bool) -> NoteText {
        let t = &self.telling;
        note::text(&t.brief, [&t.first, &t.main, &t.third], self.left(still).as_ref())
    }

    pub fn title(&self, left: Option<&note::Left>) -> String {
        left.map_or_else(|| self.telling.title.clone(), |l| format!("{} {}", self.telling.title, l.text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_app_has_a_note_of_its_own_in_windows() {
        let t = Telling::new(Alert::Limit, ["T".into(), "D".into()], ["", ""]);
        assert_eq!((t.tag().as_str(), t.asks()), ("limit", false));
        let [a, b] = ["a.exe", "b.exe"].map(|n| t.clone().about(n).tag());
        assert!(a != b && a.starts_with("limit-") && !a.contains(".exe") && a.len() < 64);
        assert!(Telling { main: "OK".into(), ..t }.asks());
    }
}
