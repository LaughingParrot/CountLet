//! Copying a text, with a short "Copied" at its button.

use super::Page;
use crate::{
    parts::{message::Speaker, views::Views},
    signal::Me,
    win::clipboard,
    Live,
};
use slint::{Timer, TimerMode};
use std::{cell::Cell, rc::Rc, time::Duration};

const STAYS: Duration = Duration::from_secs(2);

pub struct Clip {
    me: Me<Clip>,
    views: Rc<Views>,
    speaker: Rc<dyn Speaker>,
    /// The number of the button, or 0.
    copied: Cell<i32>,
    end: Timer,
}

impl Clip {
    pub fn new(views: Rc<Views>, speaker: Rc<dyn Speaker>) -> Rc<Self> {
        Rc::new_cyclic(|me| Clip { me: Me::new(me), views, speaker, copied: Cell::new(0), end: Timer::default() })
    }

    pub fn copy(&self, button: i32, text: &str) {
        let Some(owner) = self.views.settings_in_view() else { return };
        if !clipboard::copy(owner, text) {
            return self.speaker.say("The clipboard is busy. Please try again");
        }
        self.show(button);
        self.end.start(TimerMode::SingleShot, STAYS, self.me.call(|c| c.show(0)));
    }

    fn show(&self, button: i32) {
        self.copied.set(button);
        self.fill(&self.views);
    }
}

impl Page for Clip {
    fn connect(&self, _: &Live<'_>) {}

    fn fill(&self, views: &Views) {
        views.each(|l| l.set_copied(self.copied.get()));
    }
}
