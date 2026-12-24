//! Tells the user something that may need an answer: in the notification centre of Windows, or on CountLet's own card.

use crate::{
    parts::card::Card,
    widget::stage::Stage,
    win::{toast, window},
};
use std::{cell::RefCell, collections::HashMap, rc::Rc, time::Duration};

/// True for the main button, false for the other one, nothing if the user only closed it.
type Answered = Rc<dyn Fn(Option<bool>)>;

pub struct Announcer {
    stage: Rc<Stage>,
    card: Rc<Card>,
    /// What to do when a note in the notification centre is answered.
    said: RefCell<HashMap<&'static str, Answered>>,
}

impl Announcer {
    pub fn new(stage: Rc<Stage>) -> Rc<Self> {
        Rc::new(Announcer { stage, card: Rc::default(), said: RefCell::default() })
    }

    /// Uses the notification centre of Windows if CountLet is installed, or else its own card.
    /// `then` gets true for the last text, the main button, and nothing if it was closed without a choice. It is not
    /// called at all if nobody does anything.
    pub fn tell(&self, tag: &'static str, texts: [&str; 4], time: Duration, then: impl Fn(Option<bool>) + 'static) {
        let [title, text, first, main] = texts;
        let note = toast::Note { tag, title, text, buttons: [first, main], silent: false };
        if toast::is_ready() && toast::show(&note).is_ok() {
            self.said.borrow_mut().insert(tag, Rc::new(then));
            return;
        }
        self.show_card(texts, time, then);
    }

    /// Whether `tell` would take the place of a card that is open.
    pub fn is_busy(&self) -> bool {
        !toast::is_ready() && self.has_card()
    }

    pub fn answered(&self, a: toast::Answer) {
        if a.chosen == toast::CLOSED {
            // A button may be told a moment later.
            let then = self.said.borrow().get(a.tag.as_str()).cloned();
            return then.into_iter().for_each(|then| then(None));
        }
        let Some((tag, then)) = self.said.borrow_mut().remove_entry(a.tag.as_str()) else { return };
        // A click on the note itself opens what it is about, if there is something.
        match a.chosen {
            0 => then(Some(false)),
            1 => then(Some(true)),
            _ if ["crash", "failure"].contains(&tag) => then(Some(true)),
            _ => then(None),
        }
    }

    pub fn show_card(&self, texts: [&str; 4], time: Duration, then: impl Fn(Option<bool>) + 'static) {
        // Over a film on its screen, otherwise on the main screen, above the taskbar.
        let full = self.stage.sight.full(|f| f.screen);
        let screen = full.or_else(|| window::work_areas().first().copied()).unwrap_or(self.stage.body.shape());
        self.card.show(texts, self.stage.is_dark(), screen, time, then);
    }

    /// What to keep in the notification centre if the open card is not answered.
    pub fn keep_if_missed(&self, title: String, text: String) {
        self.card.keep_if_missed(title, text);
    }

    pub fn has_card(&self) -> bool {
        self.card.is_open()
    }

    pub fn close_card(&self) {
        self.card.close();
    }
}
