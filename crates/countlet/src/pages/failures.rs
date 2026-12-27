//! Tells about failures and crashes, one after the other, when nothing is in the way.

use super::help::HelpPage;
use crate::{
    announcer::{Announcer, Telling},
    diag,
    parts::{saved::Saved, views::Views},
    signal::Me,
    widget::stage::Stage,
    win::clock,
    PageName,
};
use countlet_core::{
    alerts::Alert,
    note::{Brief, Button},
    feedback::{asks_about, Crash, Subject},
    health::{Problem, Remedy},
};
use slint::{Timer, TimerMode};
use std::{cell::RefCell, collections::VecDeque, rc::Rc, time::Duration};

/// The user has settled in by then.
const FIRST_LOOK: Duration = Duration::from_secs(4);
/// While something fills the screen, or another card is open.
const LATER: Duration = Duration::from_secs(30);
/// CountLet may open while nobody is at the computer.
const CRASH_TIME: Duration = Duration::from_secs(600);

pub const CRASH_CARD: [&str; 4] = [
    "CountLet closed unexpectedly",
    "A crash report is ready. Would you like to send it to the developer?",
    "Don't send",
    "Review report",
];

/// Something to tell on a card.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Note {
    Crash(Crash),
    Failure(Problem),
}

pub struct Failures {
    me: Me<Failures>,
    saved: Rc<Saved>,
    stage: Rc<Stage>,
    announcer: Rc<Announcer>,
    help: Rc<HelpPage>,
    views: Rc<Views>,
    notes: RefCell<VecDeque<Note>>,
    look: Timer,
}

impl Failures {
    pub fn new(stage: Rc<Stage>, announcer: Rc<Announcer>, help: Rc<HelpPage>, views: Rc<Views>) -> Rc<Self> {
        Rc::new_cyclic(|me| Failures {
            me: Me::new(me),
            saved: stage.saved.clone(),
            stage,
            announcer,
            help,
            views,
            notes: RefCell::default(),
            look: Timer::default(),
        })
    }

    /// After CountLet has opened. `last` is how it ended before, if it crashed.
    pub fn start(&self, last: Option<Crash>) {
        if let Some(c) = last {
            let now = clock::utc();
            let asks = asks_about(&c, self.saved.settings().borrow().diagnostics.asked.as_ref(), now);
            if asks {
                self.saved.settings().borrow_mut().diagnostics.asked = Some((c.mark(), now));
                self.saved.save();
                self.help.crash.replace(Some(c.clone()));
                self.notes.borrow_mut().push_back(Note::Crash(c));
            } else {
                diag::forget_crash();
            }
        }
        self.look();
    }

    /// Something may have failed that the user does not know about.
    pub fn look(&self) {
        let new = diag::take_untold();
        if self.saved.settings().borrow().diagnostics.notify {
            self.notes.borrow_mut().extend(new.into_iter().map(Note::Failure));
        }
        self.tell_later(FIRST_LOOK);
        self.views.fill();
    }

    fn tell_later(&self, wait: Duration) {
        if !self.notes.borrow().is_empty() {
            self.look.start(TimerMode::SingleShot, wait, self.me.call(Failures::tell_next));
        }
    }

    fn tell_next(&self) {
        if self.announcer.has_card() || self.stage.screen_is_full() || self.announcer.is_held(Alert::Failure) {
            return self.tell_later(LATER);
        }
        let Some(note) = self.notes.borrow_mut().pop_front() else { return };
        match note {
            Note::Failure(p) => self.tell_failure(p),
            Note::Crash(c) => self.tell_crash(c),
        }
        self.tell_later(LATER);
    }

    fn tell_failure(&self, p: Problem) {
        let does = if p.remedy() == Remedy::Report { "Report issue" } else { "Open Settings" };
        let more = if p.remedy() == Remedy::Report { "You can report it" } else { "Open Settings to fix it" };
        let t = Telling::new(Alert::Failure, [p.title().into(), p.detail().into()], ["Dismiss", does])
            .with_brief(Brief::new(Alert::Failure, p.title(), more));
        self.announcer.tell(t, None, self.me.link(move |f, answer| {
            if answer == Some(Button::Main) {
                f.remedy(p);
            }
        }));
    }

    fn tell_crash(&self, c: Crash) {
        let [title, text, first, main] = CRASH_CARD;
        let t = Telling::new(Alert::Failure, [title.into(), text.into()], [first, main])
            .with_brief(Brief::new(Alert::Failure, title, "You can report it"));
        // It is asked even if failures are not to be told, because nothing is sent without an answer.
        self.announcer.ask(t, CRASH_TIME, self.me.link(move |f: &Failures, answer| {
            diag::forget_crash();
            f.help.crash.take();
            if answer == Some(Button::Main) {
                f.report(Subject::Crash(c.clone()));
            }
        }));
    }

    fn report(&self, s: Subject) {
        self.views.open_page(PageName::Help);
        self.help.start_report(Some(s));
    }

    fn remedy(&self, p: Problem) {
        match p.remedy() {
            Remedy::Report => self.report(Subject::Problem(Some(p))),
            Remedy::Shortcuts => self.views.open_page(PageName::Shortcuts),
            Remedy::Usage => self.views.open_page(PageName::Tracking),
        }
    }
}
