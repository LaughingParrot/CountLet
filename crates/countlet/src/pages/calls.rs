//! Calls: whether there is one, and the apps and websites that the user calls with.

use super::Page;
use crate::{
    lists::put_all,
    parts::{saved::Saved, views::Views},
    signal::Me,
    tracking::Tracking,
    win::call,
    CallerRow, Live,
};
use slint::VecModel;
use std::rc::Rc;

pub struct CallsPage {
    me: Me<CallsPage>,
    saved: Rc<Saved>,
    tracking: Rc<Tracking>,
    rows: Rc<VecModel<CallerRow>>,
}

impl CallsPage {
    pub fn new(saved: Rc<Saved>, tracking: Rc<Tracking>) -> Rc<Self> {
        Rc::new_cyclic(|me| CallsPage { me: Me::new(me), saved, tracking, rows: Rc::default() })
    }

    /// `i` is a place in the list. An own one that is turned off leaves it.
    fn turn(&self, (i, on): (i32, bool)) {
        let row = {
            let rows = self.saved.settings().borrow().health.calls.rows();
            usize::try_from(i).ok().and_then(|i| rows.into_iter().nth(i))
        };
        if let Some(row) = row {
            self.tracking.change_care(|h| row.names.iter().for_each(|n| h.calls.set(row.site, n, on)));
        }
    }

    fn add(&self, (kind, i): (i32, i32)) {
        if let Some((site, name, _)) = self.tracking.known.at(kind, i) {
            self.tracking.change_care(|h| h.calls.set(site, &name, true));
        }
    }
}

impl Page for CallsPage {
    fn connect(&self, l: &Live<'_>) {
        l.set_callers(self.rows.clone().into());
        l.on_say_call(call::say);
        let turn = self.me.link(CallsPage::turn);
        l.on_turn_caller(move |i, on| turn((i, on)));
        let add = self.me.link(CallsPage::add);
        l.on_add_caller(move |kind, i| add((kind, i)));
    }

    fn fill(&self, views: &Views) {
        let known = self.tracking.known.apps.borrow();
        let rows = self.saved.settings().borrow().health.calls.rows().into_iter().map(|c| {
            // An own app has only the name of its file here, but the list of apps knows a better one.
            let app = known.iter().find(|r| !c.known && !c.site && r.app.exe.eq_ignore_ascii_case(&c.names[0]));
            let name = app.map_or(c.title, |r| r.app.name.clone());
            CallerRow { name: name.into(), note: if c.site { "Website" } else { "App" }.into(), known: c.known, on: c.on }
        });
        put_all(&self.rows, rows.collect());
        views.each(|l| l.set_in_call(call::is_on()));
    }
}
