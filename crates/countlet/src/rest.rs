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
    countdown::Countdown,
    call::CallNotice,
    care::{in_minutes, Notice, Reply, SKIP},
    format::plain,
    note::{Brief, Button},
};
use slint::{Timer, TimerMode};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    time::Duration,
};

const LOOK: Duration = Duration::from_millis(500);
/// In Windows only the last seconds are counted down.
const LAST: Duration = Duration::from_secs(10);
/// Minutes until the break comes back while there is no good moment for it.
const BUSY: u8 = 2;

/// What stands beside the time that is left until a break begins by itself.
pub fn countdown(n: &Notice, later: u8) -> Telling {
    let now = clock::secs_of_day();
    let [_, why] = n.texts(now);
    let brief = Brief::new(Alert::Break, "Break in", n.brief(now).more);
    asking(["Your break starts in".into(), why], later).with_brief(brief)
}

/// About a break that begins by itself. The first button puts it off.
fn asking(texts: [String; 2], later: u8) -> Telling {
    Telling::new(Alert::Break, texts, [in_minutes(later), "Start now".into()]).with_third(SKIP)
}

/// A break that is about to begin by itself.
struct Soon {
    count: Countdown,
    /// When it was looked at last.
    seen: Duration,
    telling: Telling,
    /// The countdown is shown.
    counts: bool,
    /// Windows has told it before.
    told: bool,
}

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
    soon: RefCell<Option<Soon>>,
    next: Timer,
    /// How often a break comes and how long it lasts, as the user has set it.
    times: Cell<Option<(u16, u8)>>,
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
            soon: RefCell::default(),
            next: Timer::default(),
            times: Cell::default(),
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
        self.stop_soon();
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
        if !covers || !self.screens.open(&in_minutes(self.later()), Rc::new(ends)) {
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
    pub fn begin_soon(&self, telling: Telling) {
        if self.is_on() || self.soon.borrow().is_some() {
            return;
        }
        // A question or another countdown is in the way.
        if self.announcer.is_asking() || self.announcer.is_counting() || call::is_on() {
            return self.tracking.reply(Reply::BreakLater(BUSY));
        }
        let now = clock::now();
        let count = Countdown::new(now, self.notice());
        self.soon.replace(Some(Soon { count, seen: now, telling, counts: false, told: false }));
        if self.announcer.is_for_windows(Alert::Break) && count.long > LAST {
            self.tell_when(count.long);
        }
        self.look_soon();
    }

    /// Minutes until a break comes back that the user has put off.
    fn later(&self) -> u8 {
        self.stage.saved.settings().borrow().health.rest_later_mins
    }

    fn notice(&self) -> Duration {
        Duration::from_secs(self.stage.saved.settings().borrow().health.rest_notice_secs.into())
    }

    /// Windows can't show a countdown, so its note says the time. The last seconds are seen elsewhere.
    fn tell_when(&self, long: Duration) {
        let at = clock::text_at(clock::utc() + long.as_millis() as i64);
        let why = {
            let mut soon = self.soon.borrow_mut();
            let Some(s) = soon.as_mut() else { return };
            s.told = true;
            s.telling.text.clone()
        };
        let t = asking([format!("Your break starts at {at}"), why], self.later());
        self.announcer.tell(t, None, self.me.link(Rest::answered_soon));
    }

    fn answered_soon(&self, answer: Option<Button>) {
        if self.soon.borrow().is_none() {
            return;
        }
        self.stop_soon();
        match answer {
            Some(Button::Main) => self.begin(),
            Some(Button::Third) => self.tracking.reply(Reply::BreakSeen),
            Some(Button::First) | None => self.tracking.reply(Reply::BreakLater(self.later())),
        }
    }

    /// The countdown goes on, and at its end the break begins.
    fn look_soon(&self) {
        let now = clock::now();
        let (count, last) = {
            let mut soon = self.soon.borrow_mut();
            let Some(s) = soon.as_mut() else { return };
            (s.count, std::mem::replace(&mut s.seen, now))
        };
        if Countdown::has_slept(last, now) {
            return self.put_off_soon();
        }
        if count.is_over(now) {
            self.stop_soon();
            return self.begin();
        }
        let waits = self.announcer.is_for_windows(Alert::Break) && count.left(now) > LAST;
        if !waits {
            self.show_soon();
        }
        self.next.start(TimerMode::SingleShot, count.left(now).min(LOOK), self.me.call(Rest::look_soon));
    }

    /// Once for each countdown.
    fn show_soon(&self) {
        let (t, count, told) = {
            let mut soon = self.soon.borrow_mut();
            let Some(s) = soon.as_mut().filter(|s| !s.counts) else { return };
            s.counts = true;
            (s.telling.clone(), s.count, s.told)
        };
        self.announcer.count_down(t, count, told, self.me.link(Rest::answered_soon));
    }

    fn stop_soon(&self) {
        self.next.stop();
        if self.soon.take().is_some() {
            self.announcer.take_back(Alert::Break);
        }
    }

    /// It comes again, when somebody can see it.
    fn put_off_soon(&self) {
        if self.soon.borrow().is_some() {
            self.stop_soon();
            self.tracking.reply(Reply::BreakLater(BUSY));
        }
    }

    /// Windows is locked.
    pub fn nobody_is_there(&self) {
        self.put_off_soon();
    }

    /// The settings are different, which counts also for a countdown and a break that go on.
    pub fn follow_settings(&self) {
        let (wanted, stops, long, times) = {
            let s = self.stage.saved.settings().borrow();
            let h = &s.health;
            let wanted = s.usage.on && h.on && h.break_on && h.starts_alone();
            (wanted, s.is_frozen(clock::utc()), Duration::from_secs(u64::from(h.rest_mins) * 60), (h.break_mins, h.rest_mins))
        };
        if self.times.replace(Some(times)).is_some_and(|was| was != times) {
            // The time until the next break begins again, so what was said about this one is out of date.
            self.stop_soon();
            self.announcer.take_back(Alert::Break);
        }
        if self.soon.borrow().is_some() {
            if !wanted || stops || self.announcer.is_held(Alert::Break) {
                return self.put_off_soon();
            }
            let notice = self.notice();
            let changed = self.soon.borrow_mut().as_mut().is_some_and(|s| {
                let differs = s.count.long != notice;
                if differs {
                    (s.count, s.counts) = (s.count.of_length(notice), false);
                }
                differs
            });
            if changed {
                self.look_soon();
            }
        }
        if let Some((end, was)) = self.end.get().filter(|(_, was)| *was != long) {
            self.end.set(Some(((end + long).saturating_sub(was), long)));
            self.look();
        }
    }

    /// A call has begun. What covers the screens goes at once, and what is about to does not come.
    pub fn call_began(&self) {
        if self.is_on() {
            self.finish(false);
        } else if self.soon.borrow().is_some() {
            self.stop_soon();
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
        self.tracking.reply(match how {
            // The whole time begins again now, and not when the break began.
            Early::Skip => Reply::BreakSeen,
            Early::Later => Reply::BreakLater(self.later()),
        });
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
            self.screens.open(&in_minutes(self.later()), Rc::new(self.me.link(Rest::end_early)));
            self.look();
        }
    }

    /// CountLet closes.
    pub fn end(&self) {
        self.next.stop();
        self.finish(true);
    }
}
