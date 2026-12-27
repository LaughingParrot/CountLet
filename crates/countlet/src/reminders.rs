//! What the reminders and limits show: the pill, the notes and the pause screen.

use crate::{
    diag,
    announcer::{Announcer, Telling},
    gray::GrayScreen,
    parts::{
        message::Speaker,
        pause_screen::{Choice, PauseScreens},
    },
    rest::{countdown, Rest},
    signal::Me,
    tracking::Tracking,
    usage::Report,
    widget::stage::Stage,
    win::{clock, program, window},
};
use countlet_core::{
    log::Deed,
    alerts::Alert,
    care::{about, in_words, spent_text, Cover, Notice, Reply, Warning},
    countdown::Countdown,
    focus::FocusNotice,
    note::{Brief, Button},
    settings::at_start,
};
use slint::Timer;
use std::{ffi::c_void, rc::Rc, time::Duration};
use windows::Win32::Foundation::HWND;

/// What a question about being away from the target is about.
const AWAY: &str = "away";
const SOUND_BACK: Duration = Duration::from_millis(200);

/// Before an app or website is paused. The first button says no.
pub fn warning(title: &str, spent: i64) -> Telling {
    let texts = [format!("{} pauses in", at_start(title)), format!("You have used it for {} today.", about(spent))];
    let brief = Brief::new(Alert::Limit, "Pausing in", format!("{} today · {title}", spent_text(spent / 60_000 * 60)));
    Telling::new(Alert::Limit, texts, ["15 more minutes", "Unlimited for today"]).with_brief(brief)
}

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
        if matches!(r, Report::Focus(None)) {
            // Nothing is left to go back to, or to end.
            self.announcer.take_back_about(Alert::Focus, AWAY);
        }
        match r {
            Report::Pill { secs, window } => self.spent(*secs, HWND(*window as *mut c_void)),
            Report::PillOver => self.announcer.app_is_left(),
            Report::Notice(n) => self.notice(n.clone()),
            Report::Warning(w) => self.warn(w.as_ref()),
            Report::Locked => self.rest.nobody_is_there(),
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
        let brief = Brief::new(Alert::Spent, format!("Spent {}", spent_text(secs)), "");
        let t = Telling::new(Alert::Spent, [title, "Regular reminder".into()], ["", ""]).with_brief(brief);
        self.announcer.tell(t.about(&program::exe_of(app)), Some(app), |_| {});
    }

    fn notice(&self, n: Notice) {
        let now = clock::secs_of_day();
        let (alone, later) = {
            let h = &self.stage.saved.settings().borrow().health;
            (h.starts_alone(), h.rest_later_mins)
        };
        if alone && matches!(n, Notice::Break { .. }) {
            return self.rest.begin_soon(countdown(&n, later));
        }
        let subject = if let Notice::Limit { name, .. } = &n { name.as_str() } else { "" };
        let t = Telling::new(n.alert(), n.texts(now), n.buttons(later)).with_third(n.third()).with_brief(n.brief(now)).about(subject);
        let today = clock::next_day();
        self.announcer.tell(t, None, self.me.link(move |r, answer| {
            // What was asked yesterday says nothing about today.
            if clock::next_day() == today || !matches!(n, Notice::Limit { .. }) {
                r.answered(&n, answer);
            }
        }));
    }

    /// An app or website is about to be paused, or no longer.
    fn warn(&self, w: Option<&(Warning, i64)>) {
        self.announcer.end_countdown(Alert::Limit);
        let Some((w, left)) = w else { return };
        let (c, now) = (&w.cover, clock::now());
        let ms = |n: i64| Duration::from_millis(n.max(0) as u64);
        let count = Countdown { end: now + ms(*left), long: ms(w.long) };
        let (site, name) = (c.site, c.name.clone());
        self.announcer.count_down(warning(&c.title, c.spent).about(&c.name), count, false, self.me.link(move |r, answer| {
            match answer {
                Some(Button::Main) => r.tracking.set_free(site, &name, true),
                _ => r.tracking.reply(Reply::More { site, name: name.clone() }),
            }
        }));
    }

    /// A question about a limit that is gone, or that was lifted for today, is out of date.
    pub fn follow_settings(&self) {
        let now = clock::utc();
        let left: Vec<String> = {
            let h = &self.stage.saved.settings().borrow().health;
            h.limits.iter().filter(|l| !l.is_free(now)).map(|l| l.name.clone()).collect()
        };
        self.announcer.take_back_others(Alert::Limit, &left);
    }

    /// `answer` is nothing if the notice was only closed.
    fn answered(&self, n: &Notice, answer: Option<Button>) {
        let Some(button) = answer.filter(|b| *b != Button::Third) else {
            // To skip a break is to have seen it.
            if matches!(n, Notice::Break { .. }) {
                self.tracking.reply(Reply::BreakSeen);
            }
            return;
        };
        match (n, button == Button::Main) {
            (Notice::Limit { site, name, .. }, true) => self.tracking.reply(Reply::More { site: *site, name: name.clone() }),
            (Notice::Limit { site, name, .. }, false) => self.tracking.set_free(*site, name, true),
            (Notice::Break { .. }, true) => self.rest.begin(),
            (Notice::Break { .. }, false) => self.tracking.reply(Reply::BreakLater(self.stage.saved.settings().borrow().health.rest_later_mins)),
            (Notice::Bedtime { .. }, false) => {
                self.tracking.reply(Reply::NotTonight);
                self.gray.choose(false);
            }
            (Notice::BedtimeSoon { .. }, false) => self.tracking.reply(Reply::NotTonight),
            (Notice::Bedtime { .. } | Notice::BedtimeSoon { .. }, true) => {}
        }
    }

    /// `window` is where the user was last with the focus, or 0.
    fn focus_notice(&self, n: &FocusNotice, window: isize) {
        let away = matches!(n, FocusNotice::Away { .. });
        if !away {
            diag::did(Deed::FocusEnded);
        }
        let [first, main] = n.buttons();
        // Without an open window there is nothing to go back to.
        let main = if away && self.target_window(window).is_none() { "" } else { main };
        let t = Telling::new(Alert::Focus, n.texts(), [first, main]).with_brief(n.brief()).about(if away { AWAY } else { "" });
        self.announcer.tell(t, None, self.me.link(move |r, answer| match answer {
            Some(Button::First) => r.tracking.focus(None),
            Some(Button::Main) if away => r.target_window(window).into_iter().for_each(window::focus),
            _ => {}
        }));
    }

    /// Where the user was last with the target, or another window of an app that belongs to it.
    fn target_window(&self, last: isize) -> Option<HWND> {
        let h = HWND(last as *mut c_void);
        if last != 0 && window::is_there(h) {
            return Some(h);
        }
        let apps: Vec<String> = {
            let s = self.stage.saved.settings().borrow();
            s.focus.list().targets.iter().filter(|t| !t.site).map(|t| t.name.to_lowercase()).collect()
        };
        program::window_of(&apps)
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
