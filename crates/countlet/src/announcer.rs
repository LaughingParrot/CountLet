//! Tells the user something that may need an answer: in the notification centre of Windows, or on Countlet's own card.

use crate::{
    parts::card::Card,
    widget::stage::Stage,
    win::{toast, window},
};
use std::{cell::RefCell, collections::HashMap, rc::Rc, time::Duration};

type Answered = Rc<dyn Fn(bool)>;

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

    /// Uses the notification centre of Windows if Countlet is installed, or else its own card.
    /// `then` gets true for the last text, the main button.
    pub fn tell(&self, tag: &'static str, texts: [&str; 4], time: Duration, then: impl Fn(bool) + 'static) {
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
        let Some((tag, then)) = self.said.borrow_mut().remove_entry(a.tag.as_str()) else { return };
        // A click on the note itself opens what it is about, if there is something.
        match a.chosen {
            0 => then(false),
            1 => then(true),
            _ if ["crash", "failure"].contains(&tag) => then(true),
            _ => {}
        }
    }

    pub fn show_card(&self, texts: [&str; 4], time: Duration, then: impl Fn(bool) + 'static) {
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
