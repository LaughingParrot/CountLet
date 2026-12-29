//! What the buttons around TickLet are about, and what a click on them does. They change the same lists as the pages.

use super::focus::FocusPage;
use crate::{
    announcer::Announcer,
    parts::message::Speaker,
    signal::Me,
    tracking::Tracking,
    widget::{around::AroundPanel, hand::Hand, snap::{Snap, Verdict}, stage::Stage},
    win::{
        bars, clock,
        program::{self, Program, Seen},
        window,
    },
    LevelNote,
};
use countlet_core::{
    around::{around, press, Deed, Here},
    finding::{may_ask_for_positions, Level},
};
use std::{cell::RefCell, rc::Rc, time::Duration};
use windows::Win32::Foundation::HWND;

/// Without an answer TickLet floats.
const QUESTION_TIME: Duration = Duration::from_secs(20);

pub struct AroundPage {
    me: Me<AroundPage>,
    stage: Rc<Stage>,
    hand: Rc<Hand>,
    snap: Rc<Snap>,
    tracking: Rc<Tracking>,
    focus: Rc<FocusPage>,
    announcer: Rc<Announcer>,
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
        announcer: Rc<Announcer>,
    ) -> Rc<Self> {
        let panel = AroundPanel::new(stage.clone(), announcer.inbox());
        let page = Rc::new_cyclic(|me| AroundPage {
            me: Me::new(me),
            stage,
            hand,
            snap,
            tracking,
            focus,
            announcer,
            panel,
            here: RefCell::default(),
        });
        page.panel.wanted.connect(page.me.link(|p, ()| p.open()));
        page.panel.pressed.connect(page.me.link(AroundPage::press));
        page.panel.fits.connect(page.me.link(AroundPage::fits));
        page.snap.settled.connect(page.me.link(|p, v: Verdict| p.stage.say_level(p.note(&v))));
        page.snap.wants_picture.connect(page.me.link(|p, ()| p.ask_for_picture()));
        page
    }

    /// Esc was pressed while the panel was open.
    pub fn leave(&self) {
        self.panel.close();
    }

    /// The window in use, wherever TickLet sits. While CountLet or the desktop is in front, it is the one that was used last.
    fn window(&self) -> Option<(HWND, Program)> {
        let front = Some(window::front_window()).filter(|h| !window::ours_in_front() && bars::is_in_use(window::whole_app(*h)));
        let all = front.or_else(|| self.snap.last_app()).into_iter().chain(bars::top_window());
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
        let known = self.tracking.known.name_of(&exe);
        Here {
            title: known.unwrap_or_else(|| p.name()),
            site: self.tracking.site_in(window::whole_app(h).0 as isize),
            exe,
            ..Default::default()
        }
    }

    fn open(&self) {
        self.here.replace(self.look());
        self.panel.open(&self.view(), &self.fits_in());
    }

    /// The app that "Fits here?" is about, if it is not the one in use.
    fn fits_in(&self) -> String {
        let here = self.window().map(|(h, _)| window::whole_app(h).0 as isize);
        let elsewhere = self.snap.asks_about().is_some_and(|w| Some(w) != here);
        self.snap.app_asked_about().filter(|_| elsewhere).map(|a| self.tracking.title_of(&a)).unwrap_or_default()
    }

    fn view(&self) -> countlet_core::around::Around {
        let mut here = self.here.borrow_mut();
        here.in_title_bar = self.stage.seat.title_bar().is_some() || self.snap.floats_over().is_some();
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
        if yes { self.snap.fits() } else { self.snap.does_not_fit() }
    }

    /// What is different in this app now.
    fn note(&self, v: &Verdict) -> LevelNote {
        let no_pictures = self.stage.saved.settings().borrow().snap.pictures == Some(false);
        let (text, hint) = match (v.fits, v.to) {
            (true, _) if v.keeps_place => ("this way and place are saved", "You can change it in Settings, Position"),
            (true, _) => ("this way is saved", "Your places are not remembered. You can change it in Settings, Position"),
            (_, Level::Hand) => ("now by hand", "Drag TickLet to a place that fits. No again starts from the first step"),
            (_, Level::Picture) => ("now with a small picture", "Not right yet? Right-click TickLet and say no: next is By hand"),
            (_, Level::Positions) if no_pictures => ("now with the positions of its buttons", "Not right yet? Right-click TickLet and say no: next is By hand"),
            (_, Level::Positions) => ("now with the positions of its buttons", "Not right yet? Right-click TickLet and say no: next is a small picture"),
            (_, Level::Ask) if v.from == Level::Hand => ("asks the window again", "It began again with the first step. No goes one step further"),
            (_, Level::Ask) => ("now asks the window", "Not right yet? Right-click TickLet and say no"),
        };
        LevelNote {
            app: self.tracking.title_of(&v.app).into(),
            from: v.from as i32,
            to: v.to as i32,
            no_positions: !may_ask_for_positions(&v.class),
            fits: v.fits,
            text: text.into(),
            hint: hint.into(),
        }
    }

    fn ask_for_picture(&self) {
        let texts = [
            "Look at a small picture here?",
            "CountLet found no other place. It would look at the few places where TickLet could sit, and erase the picture at once.",
            "No, let it float",
            "Allow",
        ];
        self.announcer.show_question(texts, QUESTION_TIME, self.me.link(|p, answer| p.snap.allow_pictures(answer)));
    }
}
