//! The websites of AI chats on which the browser extension offers to add usage.

use super::Page;
use crate::{
    lists::put_all,
    parts::{saved::Saved, views::Views},
    signal::Me,
    tracking::Tracking,
    CallerRow, Live,
};
use slint::VecModel;
use std::rc::Rc;

pub struct ChatsPage {
    me: Me<ChatsPage>,
    saved: Rc<Saved>,
    tracking: Rc<Tracking>,
    rows: Rc<VecModel<CallerRow>>,
}

impl ChatsPage {
    pub fn new(saved: Rc<Saved>, tracking: Rc<Tracking>) -> Rc<Self> {
        Rc::new_cyclic(|me| ChatsPage { me: Me::new(me), saved, tracking, rows: Rc::default() })
    }

    /// `i` is a place in the list. An own one that is turned off leaves it.
    fn turn(&self, (i, on): (i32, bool)) {
        let rows = self.saved.settings().borrow().usage.chats.rows();
        if let Some(row) = usize::try_from(i).ok().and_then(|i| rows.into_iter().nth(i)) {
            self.tracking.change(|u| u.chats.set(&row.chat.site, on));
        }
    }

    /// False if the text is no website.
    fn add(&self, text: &str) -> bool {
        let mut done = false;
        self.tracking.change(|u| done = u.chats.add(text));
        done
    }
}

impl Page for ChatsPage {
    fn connect(&self, l: &Live<'_>) {
        l.set_chats(self.rows.clone().into());
        let turn = self.me.link(ChatsPage::turn);
        l.on_turn_chat(move |i, on| turn((i, on)));
        let me = self.me.weak();
        l.on_add_chat(move |text| me.upgrade().is_some_and(|p| p.add(&text)));
    }

    fn fill(&self, views: &Views) {
        let chats = &self.saved.settings().borrow().usage.chats;
        let names: Vec<_> = chats.open().into_iter().map(|c| c.name).collect();
        let row = |r: countlet_core::settings::ChatRow| CallerRow {
            name: r.chat.name.into(),
            note: r.chat.site.into(),
            known: r.known,
            on: r.on,
        };
        put_all(&self.rows, chats.rows().into_iter().map(row).collect());
        let text = if names.is_empty() { "None".to_owned() } else { names.join(", ") };
        views.each(|l| l.set_chats_text(text.as_str().into()));
    }
}
