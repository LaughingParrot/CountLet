//! What the reminders and limits show: the pill, the notes and the pause screen.

use crate::{
    announcer::Announcer,
    parts::{
        message::Speaker,
        pause_screen::{Choice, PauseScreens},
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
    pause_screens: Rc<PauseScreens>,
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
            pause_screens: Rc::default(),
            later: Timer::default(),
        })
    }

    /// Shows what is meant for this moment. False if the report is about something else.
    pub fn take(&self, r: &Report) -> bool {
        match r {
            Report::Pill { secs, window } => self.pill.show(*secs, HWND(*window as *mut c_void), self.stage.is_dark()),
            Report::PillOver => self.pill.close(),
            Report::Notice(n) => self.notice(n.clone()),
            Report::Covers(all) => self.cover(all),
            _ => return false,
        }
        true
    }

    /// A covered window has moved.
    pub fn follow_window(&self) {
        self.pause_screens.place();
    }

    pub fn follow_theme(&self) {
        self.pause_screens.set_dark(self.stage.is_dark());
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
        let then = self.me.link(move |r, answer| r.answered(&n, answer));
        self.announcer.tell(tag, [&title, &text, first, main], NOTICE_TIME, then);
    }

    /// `answer` is whether the main button was chosen, or nothing if the notice was only closed.
    fn answered(&self, n: &Notice, answer: Option<bool>) {
        let Some(main) = answer else {
            if matches!(n, Notice::Break { .. }) {
                self.tracking.reply(Reply::BreakSeen);
            }
            return;
        };
        match (n, main) {
            (Notice::Limit { site, name, .. }, true) => self.tracking.reply(Reply::More { site: *site, name: name.clone() }),
            (Notice::Limit { site, name, .. }, false) => self.tracking.set_free(*site, name, true),
            (Notice::Break { .. }, true) => {
                self.tracking.reply(Reply::BreakSeen);
                if !self.stage.timing.start_break() {
                    self.stage.say("Your current timer keeps running");
                }
            }
            (Notice::Break { .. }, false) => self.tracking.reply(Reply::BreakLater),
            (Notice::Bedtime { .. }, false) => self.tracking.reply(Reply::NotTonight),
            (Notice::Bedtime { .. } | Notice::BedtimeSoon { .. }, _) => {}
        }
    }

    // ---- The pause screens ----

    fn cover(&self, wanted: &[(Cover, isize)]) {
        let chosen = self.me.link(|r, (choice, c, window)| r.chosen(choice, c, window));
        self.pause_screens.show(wanted, self.stage.is_dark(), Rc::new(move |choice, c, window| chosen((choice, c, window))));
    }

    fn chosen(&self, choice: Choice, c: Cover, window: isize) {
        match choice {
            Choice::More => {
                self.pause_screens.lift(&c);
                self.tracking.reply(Reply::More { site: c.site, name: c.name });
            }
            Choice::Unlimited => {
                self.pause_screens.lift(&c);
                self.tracking.set_free(c.site, &c.name, true);
            }
            Choice::CloseApp => {
                self.tracking.closes_covered(window);
                // Its sound comes back first.
                Timer::single_shot(SOUND_BACK, self.me.call(move |r| r.ask_covered_to_close(window)));
            }
        }
    }

    fn ask_covered_to_close(&self, app: isize) {
        // The cover goes as soon as the app is gone. Until then the app may ask whether to save.
        if self.pause_screens.is_over(app) && !window::ask_to_close(HWND(app as *mut c_void)) {
            self.stage.say("Couldn't close this app. It may be waiting for an answer");
        }
    }
}
