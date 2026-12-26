//! The running timer or stopwatch: follows the clock and tells when something has changed.

use crate::{
    diag,
    parts::{saved::Saved, sounds::Sounds},
    signal::{Me, Signal},
    win::{clock, hub},
};
use countlet_core::{
    log::Deed,
    clicks::refused_message,
    engine::{Action, Engine, Event, Mode, Refused, State, View},
    health::Problem,
};
use slint::{Timer, TimerMode};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

/// The display was not updated in time, although the computer was awake.
const MUCH_TOO_LATE: Duration = Duration::from_secs(5);

pub enum Told {
    /// What the display shows from now on.
    Shows(View),
    /// The timer has ended, or the stopwatch has reached an interval.
    Reached(Event),
    /// The user has started, stopped or changed something.
    Used,
    /// This cannot be done now, and why.
    Refused(&'static str),
}

pub struct Timing {
    me: Me<Timing>,
    engine: RefCell<Engine>,
    saved: Rc<Saved>,
    sounds: Rc<Sounds>,
    tick: Timer,
    /// When the display is updated next, on the clock that stands still during sleep.
    due: Cell<Option<Duration>>,
    pub told: Signal<Told>,
    /// The state that the log knows.
    noted: Cell<State>,
    frozen: Cell<bool>,
    /// It was the freeze that has paused it, and not the user.
    halted: Cell<bool>,
}

fn secs(n: impl Into<u64>) -> Duration {
    Duration::from_secs(n.into())
}

impl Timing {
    pub fn new(saved: Rc<Saved>, sounds: Rc<Sounds>) -> Rc<Self> {
        let engine = {
            let s = saved.settings().borrow();
            let mut e = Engine::new(s.mode, secs(s.duration_secs), secs(s.alert_secs));
            e.set_every(secs(s.stopwatch_every_secs), clock::now());
            e.set_repeats(s.restarts);
            e
        };
        Rc::new_cyclic(|me| Timing {
            me: Me::new(me),
            engine: engine.into(),
            saved,
            sounds,
            tick: Timer::default(),
            due: Cell::new(None),
            told: Signal::default(),
            noted: Cell::new(State::Ready),
            frozen: Cell::default(),
            halted: Cell::default(),
        })
    }

    pub fn view(&self) -> View {
        self.engine.borrow().view(clock::now())
    }

    pub fn state(&self) -> State {
        self.view().state
    }

    pub fn mode(&self) -> Mode {
        self.engine.borrow().mode()
    }

    pub fn run_secs(&self) -> u32 {
        self.engine.borrow().run_length().as_secs() as u32
    }

    /// The timer begins again by itself after this run.
    pub fn will_repeat(&self) -> bool {
        self.engine.borrow().will_repeat()
    }

    /// Whether changing the mode would end something.
    pub fn is_under_way(&self) -> bool {
        matches!(self.state(), State::Running | State::Paused)
    }

    /// Brings the display up to date and sleeps until the next change.
    pub fn refresh(&self) {
        let now = clock::now();
        let event = self.engine.borrow_mut().tick(now);
        self.on_event(event);
        let v = self.engine.borrow().view(now);
        self.note(v.state);
        self.told.send(Told::Shows(v));
        let next = self.engine.borrow().next_change(now);
        hub::backup(next);
        self.check_lateness(next);
        match next {
            // A little late is safer than a little early, which would need a second look.
            Some(wait) => {
                self.tick.start(TimerMode::SingleShot, wait + Duration::from_millis(1), self.me.call(Timing::refresh));
            }
            None => self.tick.stop(),
        }
    }

    fn note(&self, now: State) {
        let was = self.noted.replace(now);
        if was != now {
            diag::did(match now {
                State::Ready => Deed::TimerStopped,
                State::Running => Deed::TimerStarted,
                State::Paused => Deed::TimerPaused,
                State::TimeUp => Deed::TimeUp,
            });
        }
    }

    fn check_lateness(&self, next: Option<Duration>) {
        let awake = clock::awake();
        let Some(due) = self.due.replace(next.map(|wait| awake + wait)) else { return };
        match awake.checked_sub(due) {
            Some(late) if late > MUCH_TOO_LATE => diag::failed(Problem::TimerLate, late.as_millis() as i64),
            Some(_) => diag::works(Problem::TimerLate),
            None => {}
        }
    }

    fn on_event(&self, event: Option<Event>) {
        match event {
            Some(e @ (Event::TimeUp | Event::Interval)) => {
                self.sounds.silence();
                self.told.send(Told::Reached(e));
            }
            // Its sound has a time of its own.
            Some(Event::AlertOver) | None => {}
        }
    }

    // ---- What the user does ----

    pub fn act(&self, a: Action) {
        if !self.refuses() {
            self.apply(a);
        }
    }

    /// Ends the current run, also while CountLet is frozen.
    pub fn end(&self) {
        self.apply(Action::Stop);
    }

    /// While CountLet is frozen, nothing begins and nothing ends.
    pub fn freeze(&self, on: bool) {
        self.frozen.set(on);
        let state = self.state();
        if on {
            self.sounds.silence();
            match state {
                State::Running => {
                    self.halted.set(true);
                    self.apply(Action::Pause);
                }
                State::TimeUp => self.end(),
                _ => {}
            }
        } else if self.halted.take() && state == State::Paused {
            self.apply(Action::Resume);
        }
        self.refresh();
    }

    fn refuses(&self) -> bool {
        if self.frozen.get() {
            self.told.send(Told::Refused("CountLet is frozen"));
        }
        self.frozen.get()
    }

    fn apply(&self, a: Action) {
        let was = self.view();
        let result = self.engine.borrow_mut().apply(a, clock::now());
        self.finish(was, result);
    }

    pub fn start_or_pause(&self) {
        if self.refuses() {
            return;
        }
        let was = self.view();
        let result = self.engine.borrow_mut().start_or_pause(clock::now());
        self.finish(was, result);
    }

    fn finish(&self, was: View, result: Result<Option<Event>, Refused>) {
        match result {
            Ok(event) => {
                self.told.send(Told::Used);
                if was.state == State::TimeUp || was.alerting {
                    self.sounds.silence();
                }
                self.on_event(event);
                self.refresh();
            }
            Err(r) => self.told.send(Told::Refused(refused_message(r, self.mode()))),
        }
    }

    /// Counts the break, without changing the length that the user has set. False if something is running, which goes on.
    pub fn start_break(&self, long: Duration) -> bool {
        if self.is_under_way() {
            return false;
        }
        if self.mode() != Mode::Timer {
            self.set_mode(Mode::Timer);
        }
        let usual = self.saved.settings().borrow().duration_secs;
        self.engine.borrow_mut().set_duration(long);
        self.act(Action::Start);
        self.engine.borrow_mut().run_once();
        self.engine.borrow_mut().set_duration(secs(usual));
        self.refresh();
        true
    }

    /// Ends any current run.
    pub fn set_mode(&self, m: Mode) {
        self.sounds.silence();
        self.engine.borrow_mut().set_mode(m);
        self.told.send(Told::Used);
        self.saved.settings().borrow_mut().mode = m;
        self.refresh();
        self.saved.changed();
    }

    /// The length of the timer, or how often the stopwatch alerts.
    pub fn set_length(&self, n: u32) {
        if self.mode() == Mode::Stopwatch {
            self.saved.settings().borrow_mut().stopwatch_every_secs = n;
            self.engine.borrow_mut().set_every(secs(n), clock::now());
        } else {
            self.saved.settings().borrow_mut().duration_secs = n;
            self.engine.borrow_mut().set_duration(secs(n));
        }
        self.refresh();
        self.saved.changed();
    }

    /// Whether the timer begins again by itself when time is up.
    pub fn set_restarts(&self, on: bool) {
        self.saved.settings().borrow_mut().restarts = on;
        self.engine.borrow_mut().set_repeats(on);
        self.refresh();
        self.saved.changed();
    }

    pub fn set_alert(&self, n: u8) {
        self.saved.settings().borrow_mut().alert_secs = n;
        self.engine.borrow_mut().set_alert(secs(n));
        self.refresh();
        self.saved.changed();
    }
}
