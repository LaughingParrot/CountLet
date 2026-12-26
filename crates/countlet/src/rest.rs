//! A break: covers every screen and keeps the computer quiet until it is over. It counts by itself, so a timer of the
//! user goes on meanwhile.

use crate::{
    diag,
    announcer::{Announcer, Telling},
    parts::{
        message::Speaker,
        rest_screen::{Early, RestScreens},
    },
    signal::Me,
    tracking::Tracking,
    widget::stage::Stage,
    win::{call, calm::{self, Calm}, clock},
};
use countlet_core::{
    log::Deed,
    alerts::Alert,
    call::CallNotice,
    care::Reply,
    format::plain,
    note::Brief,
    status::{length_text, short_length},
};
use slint::{Timer, TimerMode};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    time::Duration,
};

const LOOK: Duration = Duration::from_millis(500);
/// Minutes until the break comes back: after "Not now", after "Postpone", and while there is no good moment for it.
const NOT_NOW: u8 = 10;
const POSTPONED: u8 = 5;
const BUSY: u8 = 2;

pub struct Rest {
    me: Me<Rest>,
    stage: Rc<Stage>,
    announcer: Rc<Announcer>,
    tracking: Rc<Tracking>,
    screens: RestScreens,
    calm: RefCell<Option<Calm>>,
    /// When it is over, and how long it is.
    end: Cell<Option<(Duration, Duration)>>,
    tick: Timer,
    /// Runs before one that begins by itself.
    soon: Timer,
}

impl Rest {
    pub fn new(stage: Rc<Stage>, announcer: Rc<Announcer>, tracking: Rc<Tracking>) -> Rc<Self> {
        Rc::new_cyclic(|me| Rest {
            me: Me::new(me),
            stage,
            announcer,
            tracking,
            screens: RestScreens::default(),
            calm: RefCell::default(),
            end: Cell::default(),
            tick: Timer::default(),
            soon: Timer::default(),
        })
    }

    fn file(&self) -> Option<PathBuf> {
        self.tracking.folder().map(|f| f.join("muted-in-break.txt"))
    }

    /// Gives back what an earlier CountLet left without sound.
    pub fn repair(&self) {
        self.file().into_iter().for_each(calm::repair);
    }

    pub fn is_on(&self) -> bool {
        self.end.get().is_some()
    }

    /// Begins the break that the user has agreed to.
    pub fn begin(&self) {
        self.soon.stop();
        if self.is_on() {
            return;
        }
        let (long, covers) = {
            let h = &self.stage.saved.settings().borrow().health;
            (Duration::from_secs(u64::from(h.rest_mins) * 60), h.rest_covers)
        };
        if covers && call::is_on() {
            return self.wait_for_call(CallNotice::BreakAsked);
        }
        self.tracking.reply(Reply::BreakSeen);
        let ends = self.me.link(Rest::end_early);
        if !covers || !self.screens.open(Rc::new(ends)) {
            if !self.stage.timing.start_break(long) {
                self.stage.say("Your current timer keeps running");
            }
            return;
        }
        self.calm.replace(self.file().and_then(Calm::start));
        self.end.set(Some((clock::now() + long, long)));
        self.tracking.in_break(true);
        diag::did(Deed::BreakStarted);
        self.tick.start(TimerMode::Repeated, LOOK, self.me.call(Rest::look));
        self.look();
    }

    /// Tells that a break is about to begin by itself. Without an answer it does.
    pub fn begin_soon(&self, why: &str, short: &str) {
        if self.is_on() || self.soon.running() {
            return;
        }
        if self.announcer.has_card() || call::is_on() {
            return self.tracking.reply(Reply::BreakLater(BUSY));
        }
        // So long the user can still say no.
        let secs = u32::from(self.stage.saved.settings().borrow().health.rest_notice_secs);
        let notice = Duration::from_secs(secs.into());
        self.soon.start(TimerMode::SingleShot, notice, self.me.call(|r| {
            r.announcer.take_back(Alert::Break);
            r.begin();
        }));
        let title = format!("Your break starts in {}", length_text(secs));
        // It appears where the user wants break reminders, as long as the countdown runs.
        let t = Telling::new(Alert::Break, [title, why.into()], ["Not now", "Start now"])
            .with_brief(Brief::new(Alert::Break, format!("Break in {}", short_length(secs)), short));
        let may_vanish = self.announcer.is_for_windows(Alert::Break);
        self.announcer.count_down(t, notice, self.me.link(move |r: &Rest, answer: Option<bool>| {
            if !r.soon.running() || (may_vanish && answer.is_none()) {
                return;
            }
            r.soon.stop();
            r.announcer.take_back(Alert::Break);
            match answer {
                Some(true) => r.begin(),
                _ => r.tracking.reply(Reply::BreakLater(NOT_NOW)),
            }
        }));
    }

    /// A call has begun. What covers the screens goes at once, and what is about to does not come.
    pub fn call_began(&self) {
        if self.is_on() {
            self.finish(false);
        } else if self.soon.running() {
            self.soon.stop();
            self.announcer.take_back(Alert::Break);
        } else {
            return;
        }
        self.wait_for_call(CallNotice::BreakEnded);
    }

    fn wait_for_call(&self, n: CallNotice) {
        self.tracking.reply(Reply::BreakLater(BUSY));
        self.announcer.tell_in_call(n);
    }

    fn look(&self) {
        let Some((end, long)) = self.end.get() else { return };
        let left = end.saturating_sub(clock::now());
        if left.is_zero() {
            self.finish(false);
            self.tracking.reply(Reply::BreakTaken);
            return self.announcer.ring(Alert::Break);
        }
        self.screens.hold();
        let secs = left.as_millis().div_ceil(1000) as u64;
        self.screens.show(&plain(secs), 1.0 - left.as_secs_f32() / long.as_secs_f32());
    }

    /// Esc.
    pub fn skip(&self) {
        if self.is_on() {
            self.end_early(Early::Skip);
        }
    }

    fn end_early(&self, how: Early) {
        self.finish(false);
        if how == Early::Later {
            self.tracking.reply(Reply::BreakLater(POSTPONED));
        }
    }

    fn finish(&self, wait: bool) {
        self.tick.stop();
        self.screens.close();
        if self.end.take().is_some() {
            self.tracking.in_break(false);
            diag::did(Deed::BreakEnded);
        }
        if let Some(c) = self.calm.take() {
            c.end(wait);
        }
    }

    /// The monitors are different now.
    pub fn fit(&self) {
        if self.is_on() {
            self.screens.open(Rc::new(self.me.link(Rest::end_early)));
            self.look();
        }
    }

    /// CountLet closes.
    pub fn end(&self) {
        self.soon.stop();
        self.finish(true);
    }
}
