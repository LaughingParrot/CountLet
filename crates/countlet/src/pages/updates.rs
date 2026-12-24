//! The part of the General page about new versions.

use super::Page;
use crate::{
    parts::{saved::Saved, views::Views},
    signal::Me,
    updates::Updates,
    win::update,
    Live,
};
use std::rc::Rc;

pub struct UpdatesPage {
    me: Me<UpdatesPage>,
    saved: Rc<Saved>,
    updates: Rc<Updates>,
}

impl UpdatesPage {
    pub fn new(saved: Rc<Saved>, updates: Rc<Updates>) -> Rc<Self> {
        Rc::new_cyclic(|me| UpdatesPage { me: Me::new(me), saved, updates })
    }
}

impl Page for UpdatesPage {
    fn connect(&self, l: &Live<'_>) {
        l.on_set_update_look(self.me.link(|p, on| p.updates.set_look(on)));
        l.on_set_update_install(self.me.link(|p, on| p.updates.set_install(on)));
        l.on_press_update(self.me.call(|p| p.updates.press()));
    }

    fn fill(&self, views: &Views) {
        let (text, button, ready) = self.updates.words();
        let u = self.saved.settings().borrow().updates.clone();
        let can = update::is_installed();
        views.each(|l| {
            l.set_update_look(u.look);
            l.set_update_install(u.install && can);
            l.set_update_installs(can);
            l.set_update_text(text.as_str().into());
            l.set_update_button(button.into());
            l.set_update_ready(ready);
        });
    }
}
