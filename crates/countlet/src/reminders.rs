//! What the reminders and limits show: the pill, the notes and the pause screen.

use crate::{
    announcer::Announcer,
    parts::{
        message::Speaker,
        pause_screen::{Choice, PauseScreen},
        pill::Pill,
    },
    signal::Me,
    tracking::Tracking,
    usage::Report,
    widget::stage::Stage,
    win::{clock, window},
};
use countlet_core::care::{Cover, Notice, Reply};
use slint::{Timer, TimerMode};
use std::{ffi::c_void, rc::Rc, time::Duration};
use windows::Win32::Foundation::HWND;

const NOTICE_TIME: Duration = Duration::from_secs(20);
/// While another card is open.
const NEXT_CARD: Duration = Duration::from_secs(10);
const SOUND_BACK: Duration = Duration::from_millis(200);

pub struct Reminders {
    me: Me<Reminders>,
    stage: Rc<Stage>,
    announcer: Rc<Announcer>,
    tracking: Rc<Tracking>,
    pill: Rc<Pill>,
    pause_screen: Rc<PauseScreen>,
    later: Timer,
}

impl Reminders {
    pub fn new(stage: Rc<Stage>, announcer: Rc<Announcer>, tracking: Rc<Tracking>) -> Rc<Self> {
        Rc::new_cyclic(|me| Reminders {
            me: Me::new(me),
            stage,
            announcer,
            tracking,
            pill: Rc::default(),
            pause_screen: Rc::default(),
            later: Timer::default(),
        })
    }

    /// Shows what is meant for this moment. False if the report is about something else.
    pub fn take(&self, r: &Report) -> bool {
        match r {
            Report::Pill { secs, window } => self.pill.show(*secs, HWND(*window as *mut c_void), self.stage.is_dark()),
            Report::PillOver => self.pill.close(),
            Report::Notice(n) => self.notice(n.clone()),
            Report::Cover(c) => self.cover(c.clone()),
            _ => return false,
        }
        true
    }

    /// The covered window has moved.
    pub fn follow_window(&self) {
        self.pause_screen.place();
    }

    pub fn follow_theme(&self) {
        self.pause_screen.set_dark(self.stage.is_dark());
    }

    fn notice(&self, n: Notice) {
        if self.announcer.is_busy() {
            self.later.start(TimerMode::SingleShot, NEXT_CARD, self.me.call(move |r| r.notice(n.clone())));
            return;
        }
        let (tag, first, main) = match n {
            Notice::Limit { .. } => ("limit", "Unlimited for today", "15 more minutes"),
            Notice::Break { .. } => ("break", "In 10 minutes", "Start break"),
            Notice::Bedtime { .. } => ("bedtime", "Not tonight", "OK"),
            Notice::BedtimeSoon { .. } => ("bedtime", "", "OK"),
        };
        let [title, text] = n.texts(clock::secs_of_day());
        let then = self.me.link(move |r, main| r.answered(&n, main));
        self.announcer.tell(tag, [&title, &text, first, main], NOTICE_TIME, then);
    }

    /// `main` is whether the main button was chosen.
    fn answered(&self, n: &Notice, main: bool) {
        match (n, main) {
            (Notice::Limit { site, name, .. }, true) => self.tracking.reply(Reply::More { site: *site, name: name.clone() }),
            (Notice::Limit { site, name, .. }, false) => self.tracking.set_free(*site, name, true),
            (Notice::Break { .. }, true) => {
                if !self.stage.timing.start_break() {
                    self.stage.say("Your current timer keeps running");
                }
            }
            (Notice::Break { .. }, false) => self.tracking.reply(Reply::BreakLater),
            (Notice::Bedtime { .. }, false) => self.tracking.reply(Reply::NotTonight),
            (Notice::Bedtime { .. } | Notice::BedtimeSoon { .. }, _) => {}
        }
    }

    // ---- The pause screen ----

    fn cover(&self, wanted: Option<(Cover, isize)>) {
        let Some((c, under)) = wanted else { return self.pause_screen.close() };
        let (chosen, limit) = (Rc::new(self.me.link(|r, (choice, c): (Choice, Cover)| r.chosen(choice, c))), c.clone());
        self.pause_screen.show(&c, under, self.stage.is_dark(), move |choice| chosen((choice, limit.clone())));
    }

    fn chosen(&self, choice: Choice, c: Cover) {
        match choice {
            Choice::More => {
                self.pause_screen.close();
                self.tracking.reply(Reply::More { site: c.site, name: c.name });
            }
            Choice::Unlimited => {
                self.pause_screen.close();
                self.tracking.set_free(c.site, &c.name, true);
            }
            Choice::CloseApp => {
                self.tracking.closes_covered();
                // Its sound comes back first.
                Timer::single_shot(SOUND_BACK, self.me.call(Reminders::ask_covered_to_close));
            }
        }
    }

    fn ask_covered_to_close(&self) {
        // The cover goes as soon as the app is gone. Until then the app may ask whether to save.
        if self.pause_screen.app().is_some_and(|app| !window::ask_to_close(app)) {
            self.stage.say("Couldn't close this app. It may be waiting for an answer");
        }
    }
}
