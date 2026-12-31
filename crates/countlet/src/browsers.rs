//! Tells the user when the extension in an open browser has stopped, because websites are not counted then.

use crate::{
    diag,
    announcer::{Announcer, Telling},
    parts::{saved::Saved, views::Views},
    signal::Me,
    tracking::Tracking,
    usage::Report,
    win::program,
    PageName,
};
use countlet_core::{alerts::Alert, browser, log::Deed, note::{Brief, Button}};
use slint::{Timer, TimerMode};
use std::{cell::RefCell, rc::Rc, time::Duration};

/// An extension that is being updated, and a browser that starts again, are back sooner.
const PATIENCE: Duration = Duration::from_secs(20);

pub struct BrowserWatch {
    me: Me<BrowserWatch>,
    saved: Rc<Saved>,
    tracking: Rc<Tracking>,
    announcer: Rc<Announcer>,
    views: Rc<Views>,
    /// The browsers that were connected at the last word, and those that are not any more.
    known: RefCell<Vec<String>>,
    missing: RefCell<Vec<String>>,
    wait: Timer,
}

impl BrowserWatch {
    pub fn new(saved: Rc<Saved>, tracking: Rc<Tracking>, announcer: Rc<Announcer>, views: Rc<Views>) -> Rc<Self> {
        Rc::new_cyclic(|me| BrowserWatch {
            me: Me::new(me),
            saved,
            tracking,
            announcer,
            views,
            known: RefCell::default(),
            missing: RefCell::default(),
            wait: Timer::default(),
        })
    }

    pub fn take(&self, r: &Report) {
        let Report::Browsers(now) = r else { return };
        let now: Vec<String> = now.iter().map(|b| b.exe.clone()).collect();
        let before = self.known.replace(now.clone());
        if now.iter().any(|exe| !before.contains(exe)) {
            diag::did(Deed::BrowserConnected);
        }
        if before.iter().any(|exe| !now.contains(exe)) {
            diag::did(Deed::BrowserLost);
        }
        let mut missing = self.missing.borrow_mut();
        missing.retain(|exe| !now.contains(exe));
        let gone: Vec<_> = before.into_iter().filter(|exe| !now.contains(exe) && !missing.contains(exe)).collect();
        if !gone.is_empty() {
            missing.extend(gone);
            self.look_later();
        }
    }

    fn look_later(&self) {
        self.wait.start(TimerMode::SingleShot, PATIENCE, self.me.call(BrowserWatch::look));
    }

    fn look(&self) {
        if self.announcer.is_held(Alert::Browser) {
            // It is still true afterwards, unless the browser connects again.
            return self.look_later();
        }
        let missing = self.missing.take();
        if !self.saved.settings().borrow().usage.needs_browsers() || !self.tracking.is_running() {
            return;
        }
        let Some(exe) = missing.into_iter().find(|exe| program::has_window(exe)) else { return };
        let title = format!("The extension in {} has stopped", browser::title(&exe));
        let text = "Your time on websites there isn't counted. Look in Usage tracking to connect it again.".into();
        let t = Telling::new(Alert::Browser, [title, text], ["", "Open"])
            .with_brief(Brief::new(Alert::Browser, "Extension stopped", "Websites aren't counted"));
        self.announcer.tell(t, None, self.me.link(|b, answer| {
            if answer == Some(Button::Main) {
                b.views.open_page(PageName::Tracking);
            }
        }));
    }
}
