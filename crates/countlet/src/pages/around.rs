//! What the buttons around TickLet are about, and what a click on them does. They change the same lists as the pages.

use super::focus::FocusPage;
use crate::{
    parts::message::Speaker,
    signal::Me,
    tracking::Tracking,
    widget::{around::AroundPanel, hand::Hand, inbox::Inbox, snap::Snap, stage::Stage},
    win::{
        bars, clock,
        program::{self, Program, Seen},
        window,
    },
};
use countlet_core::around::{around, press, Deed, Here};
use std::{cell::RefCell, rc::Rc};
use windows::Win32::Foundation::HWND;

pub struct AroundPage {
    me: Me<AroundPage>,
    stage: Rc<Stage>,
    hand: Rc<Hand>,
    snap: Rc<Snap>,
    tracking: Rc<Tracking>,
    focus: Rc<FocusPage>,
    panel: Rc<AroundPanel>,
    /// The app or website of the open panel. It stays the same, whatever comes to the front meanwhile.
    here: RefCell<Here>,
}

impl AroundPage {
    pub fn new(
        stage: Rc<Stage>,
        hand: Rc<Hand>,
        snap: Rc<Snap>,
        tracking: Rc<Tracking>,
        focus: Rc<FocusPage>,
        inbox: Rc<Inbox>,
    ) -> Rc<Self> {
        let panel = AroundPanel::new(stage.clone(), inbox);
        let page = Rc::new_cyclic(|me| AroundPage {
            me: Me::new(me),
            stage,
            hand,
            snap,
            tracking,
            focus,
            panel,
            here: RefCell::default(),
        });
        page.panel.wanted.connect(page.me.link(|p, ()| p.open()));
        page.panel.pressed.connect(page.me.link(AroundPage::press));
        page.panel.fits.connect(page.me.link(AroundPage::fits));
        page
    }

    /// The window that TickLet sits on, or else the one in use.
    fn window(&self) -> Option<(HWND, Program)> {
        let seat = self.stage.seat.title_bar();
        let front = (!window::ours_in_front()).then(window::front_window);
        let all = seat.or(front).into_iter().chain(bars::top_window());
        all.into_iter().find_map(|h| match program::behind(h) {
            Seen::App(p) => Some((h, p)),
            _ => None,
        })
    }

    fn look(&self) -> Here {
        let Some((h, p)) = self.window().filter(|(_, p)| p.exe != program::DESKTOP) else { return Here::default() };
        let exe = p.exe.to_lowercase();
        #[cfg(test)]
        let exe = crate::win::pretend::here().map_or(exe, |_| crate::win::pretend::EDITOR.into());
        let known = self.tracking.known.apps.borrow().iter().find(|r| r.app.exe.eq_ignore_ascii_case(&exe)).map(|r| r.app.name.clone());
        Here {
            title: known.unwrap_or_else(|| p.name()),
            site: self.tracking.site_in(window::whole_app(h).0 as isize),
            exe,
            ..Default::default()
        }
    }

    fn open(&self) {
        self.here.replace(self.look());
        self.panel.open(&self.view());
    }

    fn view(&self) -> countlet_core::around::Around {
        let mut here = self.here.borrow_mut();
        here.snapped = self.stage.seat.title_bar().is_some();
        here.target_runs = self.focus.is_running();
        around(&self.stage.saved.settings().borrow(), &here, clock::utc())
    }

    fn press(&self, d: Deed) {
        match d {
            Deed::SwitchShape => self.hand.switch_shape(),
            Deed::Target => {
                self.panel.close();
                return self.focus.toggle();
            }
            Deed::TickLet => {
                self.panel.close();
                self.stage.saved.set(|s| s.ticklet = false);
                return self.stage.say("TickLet is off. Its switch is in the quick panel");
            }
            _ => {
                let here = self.here.borrow().clone();
                if !self.tracking.press(|s| press(s, d, &here, clock::utc())) {
                    self.stage.say("One of your rules covers this. You can change it in the settings");
                }
                if d == Deed::Snapping {
                    self.snap.exceptions_changed();
                }
            }
        }
        self.panel.show(&self.view());
    }

    fn fits(&self, yes: bool) {
        self.panel.close();
        if !yes {
            self.press(Deed::Snapping);
        }
    }
}
