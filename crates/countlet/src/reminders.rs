//! What the reminders and limits show: the pill, the notes and the pause screen.

use crate::{
    diag,
    announcer::{Announcer, Telling},
    gray::GrayScreen,
    parts::{
        message::Speaker,
        pause_screen::{Choice, PauseScreens},
    },
    rest::Rest,
    signal::Me,
    tracking::Tracking,
    usage::Report,
    widget::stage::Stage,
    win::{clock, program, window},
};
use countlet_core::{
    log::Deed,
    alerts::Alert,
    care::{in_words, spent_text, Cover, Notice, Reply},
    focus::FocusNotice,
    note::Brief,
};
use slint::Timer;
use std::{ffi::c_void, rc::Rc, time::Duration};
use windows::Win32::Foundation::HWND;

const SOUND_BACK: Duration = Duration::from_millis(200);
/// Minutes until a break that the user has put off.
const LATER: u8 = 10;

pub struct Reminders {
    me: Me<Reminders>,
    stage: Rc<Stage>,
    announcer: Rc<Announcer>,
    tracking: Rc<Tracking>,
    rest: Rc<Rest>,
    gray: Rc<GrayScreen>,
    pause_screens: Rc<PauseScreens>,
}

impl Reminders {
    pub fn new(
        stage: Rc<Stage>,
        announcer: Rc<Announcer>,
        tracking: Rc<Tracking>,
        rest: Rc<Rest>,
        gray: Rc<GrayScreen>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|me| Reminders {
            me: Me::new(me),
            stage,
            announcer,
            tracking,
            rest,
            gray,
            pause_screens: Rc::default(),
        })
    }

    /// Shows what is meant for this moment. False if the report is about something else.
    pub fn take(&self, r: &Report) -> bool {
        match r {
            Report::Pill { secs, window } => self.spent(*secs, HWND(*window as *mut c_void)),
            Report::PillOver => self.announcer.app_is_left(),
            Report::Notice(n) => self.notice(n.clone()),
            Report::CallNotice(n) => self.announcer.tell_in_call(*n),
            Report::FocusNotice(n, window) => self.focus_notice(n, *window),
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

    /// So long the user has spent in the app of this window today.
    fn spent(&self, secs: i64, app: HWND) {
        let title = format!("{} spent here today", in_words(secs));
        let time = spent_text(secs);
        let brief = Brief { time: time.clone(), ..Brief::new(Alert::Spent, format!("Spent {time}"), "") };
        let t = Telling::new(Alert::Spent, [title, "Regular reminder".into()], ["", ""]).with_brief(brief);
        self.announcer.tell(t.about(&program::exe_of(app)), Some(app), |_| {});
    }

    fn notice(&self, n: Notice) {
        let buttons = match n {
            Notice::Limit { .. } => ["Unlimited for today", "15 more minutes"],
            Notice::Break { .. } => ["In 10 minutes", "Start break"],
            Notice::Bedtime { .. } => ["Not tonight", "OK"],
            Notice::BedtimeSoon { .. } => ["", "OK"],
        };
        let now = clock::secs_of_day();
        let alone = {
            let h = &self.stage.saved.settings().borrow().health;
            h.rest_covers && h.rest_alone
        };
        if alone && matches!(n, Notice::Break { .. }) {
            let [_, why] = n.texts(now);
            return self.rest.begin_soon(&why, &n.brief(now).more);
        }
        let subject = if let Notice::Limit { name, .. } = &n { name.as_str() } else { "" };
        let t = Telling::new(n.alert(), n.texts(now), buttons).with_brief(n.brief(now)).about(subject);
        self.announcer.tell(t, None, self.me.link(move |r, answer| r.answered(&n, answer)));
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
            (Notice::Break { .. }, true) => self.rest.begin(),
            (Notice::Break { .. }, false) => self.tracking.reply(Reply::BreakLater(LATER)),
            (Notice::Bedtime { .. }, false) => {
                self.tracking.reply(Reply::NotTonight);
                self.gray.choose(false);
            }
            (Notice::Bedtime { .. } | Notice::BedtimeSoon { .. }, _) => {}
        }
    }

    /// `window` is where the user was last with the focus, or 0.
    fn focus_notice(&self, n: &FocusNotice, window: isize) {
        let buttons = match n {
            FocusNotice::Away { .. } => ["End target", "Back to target"],
            FocusNotice::Over { .. } => ["", "OK"],
        };
        let away = matches!(n, FocusNotice::Away { .. });
        if !away {
            diag::did(Deed::FocusEnded);
        }
        let t = Telling::new(Alert::Focus, n.texts(), buttons).with_brief(n.brief());
        self.announcer.tell(t, None, self.me.link(move |r, answer| match answer {
            Some(false) => r.tracking.focus(None),
            Some(true) if away && window != 0 => window::focus(HWND(window as *mut c_void)),
            _ => {}
        }));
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
