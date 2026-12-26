//! A rest for all of CountLet, the timer as well.

use super::{pause_end, pause_for, pause_until, paused_until, Page};
use crate::{
    parts::{saved::Saved, views::Views},
    signal::Me,
    tracking::Tracking,
    Live,
};
use std::rc::Rc;

pub struct FreezePage {
    me: Me<FreezePage>,
    saved: Rc<Saved>,
    tracking: Rc<Tracking>,
}

impl FreezePage {
    pub fn new(saved: Rc<Saved>, tracking: Rc<Tracking>) -> Rc<Self> {
        Rc::new_cyclic(|me| FreezePage { me: Me::new(me), saved, tracking })
    }
}

impl Page for FreezePage {
    fn connect(&self, l: &Live<'_>) {
        l.on_freeze(self.me.link(|p, how| p.tracking.freeze(pause_until(how))));
        let f = self.me.link(|p, long| {
            if let Some(until) = pause_for(long) {
                p.tracking.freeze(Some(until));
            }
        });
        l.on_pause_end(pause_end);
        l.on_freeze_for(move |h, m| f((h, m)));
    }

    fn fill(&self, views: &Views) {
        let text = paused_until(self.saved.settings().borrow().frozen_until);
        views.each(|l| l.set_frozen(text.clone()));
    }
}
