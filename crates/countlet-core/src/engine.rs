//! The timer and stopwatch. The caller passes in the time, so every rule can be tested.

use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    Timer,
    Stopwatch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Ready,
    Running,
    Paused,
    TimeUp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Start,
    Resume,
    Pause,
    Restart,
    Stop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    TimeUp,
    /// The stopwatch has run for another interval. It goes on.
    Interval,
    AlertOver,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    NothingToPause,
    AlreadyStopped,
    NothingToResume,
    AlreadyRunning,
}

/// What the widget shows at one moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub secs: u64,
    pub fraction: f32,
    pub state: State,
    pub low: bool,
    pub final_time: Option<u64>,
    /// The stopwatch has just reached an interval.
    pub alerting: bool,
}

/// Times are kept as fixed points, never as a running count, so a late tick cannot cause drift.
#[derive(Debug, Clone, Copy)]
enum Phase {
    Ready {
        final_time: Option<Duration>,
    },
    /// `used` was already spent before `since`.
    Running {
        since: Duration,
        used: Duration,
    },
    Paused {
        used: Duration,
    },
    TimeUp {
        since: Duration,
    },
}

#[derive(Debug)]
pub struct Engine {
    mode: Mode,
    duration: Duration,
    /// The length of the current run; `duration` may change while it runs.
    run: Duration,
    alert: Duration,
    phase: Phase,
    /// The stopwatch alerts each time it has run this long.
    every: Duration,
    /// How many intervals of this run are already announced.
    reached: u128,
    /// When the present interval alert began.
    alert_since: Option<Duration>,
    /// The timer begins again by itself after its alert.
    repeats: bool,
    /// This run does not, whatever the user has set.
    single: bool,
}

/// What the display has room for.
const LONGEST: Duration = Duration::from_secs(100 * 3600);

type Outcome = Result<Option<Event>, Refused>;

impl Engine {
    pub fn new(mode: Mode, duration: Duration, alert: Duration) -> Self {
        Engine {
            mode,
            duration,
            run: duration,
            alert,
            phase: Phase::Ready { final_time: None },
            every: Duration::from_secs(60),
            reached: 0,
            alert_since: None,
            repeats: false,
            single: false,
        }
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Applies from the next start or restart.
    pub fn set_duration(&mut self, d: Duration) {
        self.duration = d;
    }

    pub fn set_alert(&mut self, d: Duration) {
        self.alert = d;
    }

    /// Whether the timer begins again by itself. Applies to the current run too.
    pub fn set_repeats(&mut self, on: bool) {
        self.repeats = on;
    }

    /// The current run ends for good, for example a break.
    pub fn run_once(&mut self) {
        self.single = true;
    }

    /// The current run has a length of its own, such as that of a break.
    pub fn is_single(&self) -> bool {
        self.single
    }

    /// Another run follows the current one by itself.
    pub fn will_repeat(&self) -> bool {
        self.repeats && !self.single && self.mode == Mode::Timer
    }

    /// How often the stopwatch alerts. Applies at once; intervals already passed stay silent.
    pub fn set_every(&mut self, d: Duration, now: Duration) {
        self.every = d.max(Duration::from_secs(1));
        self.reached = self.intervals(now);
    }

    fn intervals(&self, now: Duration) -> u128 {
        self.used(now).as_nanos() / self.every.as_nanos().max(1)
    }

    /// How long the sound and the glow last. A stopwatch alert ends before the next one is due.
    pub fn alert_length(&self) -> Duration {
        if self.mode == Mode::Stopwatch {
            self.alert.min(self.every)
        } else {
            self.alert
        }
    }

    /// Stops the current run.
    pub fn set_mode(&mut self, m: Mode) {
        if m != self.mode {
            self.alert_since = None;
            self.mode = m;
            self.phase = Phase::Ready { final_time: None };
        }
    }

    fn used(&self, now: Duration) -> Duration {
        match self.phase {
            Phase::Running { since, used } => used + now.saturating_sub(since),
            Phase::Paused { used } => used,
            Phase::Ready { final_time } => final_time.unwrap_or_default(),
            Phase::TimeUp { .. } => self.run,
        }
    }

    fn begin(&mut self, now: Duration) {
        self.run = self.duration;
        self.reached = 0;
        self.single = false;
        self.phase = Phase::Running { since: now, used: Duration::ZERO };
    }

    /// Notices the end of the timer or of an alert, and each interval of the stopwatch.
    pub fn tick(&mut self, now: Duration) -> Option<Event> {
        match self.phase {
            Phase::Running { .. } if self.mode == Mode::Timer && self.used(now) >= self.run => {
                self.phase = Phase::TimeUp { since: now };
                Some(Event::TimeUp)
            }
            Phase::Running { .. } if self.mode == Mode::Stopwatch => {
                let reached = self.intervals(now);
                if reached > self.reached {
                    self.reached = reached;
                    self.alert_since = Some(now);
                    return Some(Event::Interval);
                }
                let over = self.alert_since.is_some_and(|t| now.saturating_sub(t) >= self.alert_length());
                over.then(|| {
                    self.alert_since = None;
                    Event::AlertOver
                })
            }
            Phase::TimeUp { since } if now.saturating_sub(since) >= self.alert => {
                // The new run gets its full length, also if the computer slept meanwhile.
                if self.will_repeat() {
                    self.begin(now);
                } else {
                    self.phase = Phase::Ready { final_time: None };
                }
                Some(Event::AlertOver)
            }
            _ => None,
        }
    }

    pub fn apply(&mut self, a: Action, now: Duration) -> Outcome {
        let event = self.tick(now);
        // A pause or stop that arrives as the timer ends must not swallow the alert.
        if event == Some(Event::TimeUp) && matches!(a, Action::Pause | Action::Stop) {
            return Ok(event);
        }
        // Starting a running stopwatch changes nothing, but its alert must still be heard.
        if event == Some(Event::Interval) && matches!(a, Action::Start | Action::Resume) {
            return Ok(event);
        }
        match (a, self.phase) {
            (Action::Restart, _) => self.begin(now),
            (Action::Start | Action::Resume, Phase::Paused { used }) => {
                self.phase = Phase::Running { since: now, used };
            }
            (Action::Start | Action::Resume, Phase::Running { .. }) => return Err(Refused::AlreadyRunning),
            (Action::Start, _) => self.begin(now),
            (Action::Resume, _) => return Err(Refused::NothingToResume),
            (Action::Pause, Phase::Running { .. }) => {
                self.phase = Phase::Paused { used: self.used(now) };
            }
            (Action::Pause, _) => return Err(Refused::NothingToPause),
            (Action::Stop, Phase::Running { .. } | Phase::Paused { .. }) => {
                let final_time = (self.mode == Mode::Stopwatch).then(|| self.used(now));
                self.phase = Phase::Ready { final_time };
            }
            (Action::Stop, Phase::TimeUp { .. }) => self.phase = Phase::Ready { final_time: None },
            (Action::Stop, Phase::Ready { .. }) => return Err(Refused::AlreadyStopped),
        }
        // Whoever acts has noticed the alert.
        self.alert_since = None;
        Ok(None)
    }

    /// Gives the current run more time, or less: a timer has so many seconds more left, and a stopwatch has counted so
    /// many more. False if nothing is under way, or if that is not possible.
    pub fn shift(&mut self, by: i64, now: Duration) -> bool {
        // What is over already must be told first.
        if self.tick(now).is_some_and(|e| e != Event::AlertOver) {
            return false;
        }
        let used = self.used(now);
        let moved = |d: Duration| {
            let step = Duration::from_secs(by.unsigned_abs());
            if by < 0 { d.checked_sub(step) } else { d.checked_add(step).filter(|d| *d < LONGEST) }
        };
        if self.mode == Mode::Timer {
            let Some(run) = moved(self.run).filter(|run| self.is_under_way() && *run >= used + Duration::from_secs(1)) else { return false };
            self.run = run;
            return true;
        }
        let Some(new) = moved(used) else { return false };
        self.phase = match self.phase {
            Phase::Running { .. } => Phase::Running { since: now, used: new },
            Phase::Paused { .. } => Phase::Paused { used: new },
            _ => return false,
        };
        // Intervals that were skipped stay silent.
        self.reached = self.intervals(now);
        true
    }

    fn is_under_way(&self) -> bool {
        matches!(self.phase, Phase::Running { .. } | Phase::Paused { .. })
    }

    pub fn start_or_pause(&mut self, now: Duration) -> Outcome {
        let a = match self.phase {
            Phase::Running { .. } => Action::Pause,
            _ => Action::Start,
        };
        self.apply(a, now)
    }

    /// Length of the current run, or of the next one when ready. For a stopwatch, its interval.
    pub fn run_length(&self) -> Duration {
        if self.mode == Mode::Stopwatch {
            self.every
        } else if matches!(self.phase, Phase::Ready { .. }) {
            self.duration
        } else {
            self.run
        }
    }

    pub fn view(&self, now: Duration) -> View {
        let used = self.used(now);
        let state = match self.phase {
            Phase::Ready { .. } => State::Ready,
            Phase::Running { .. } => State::Running,
            Phase::Paused { .. } => State::Paused,
            Phase::TimeUp { .. } => State::TimeUp,
        };
        if self.mode == Mode::Stopwatch {
            let final_time = match self.phase {
                Phase::Ready { final_time } => final_time.map(|d| d.as_secs()),
                _ => None,
            };
            let part = Duration::from_nanos_u128(used.as_nanos() % self.every.as_nanos().max(1));
            let fraction = part.div_duration_f64(self.every) as f32;
            let alerting = self.alert_since.is_some();
            return View { secs: used.as_secs(), fraction, state, low: false, final_time, alerting };
        }
        let total = if state == State::Ready { self.duration } else { self.run };
        let left = total.saturating_sub(used);
        let secs = left.as_secs() + u64::from(left.subsec_nanos() > 0);
        let fraction = if total.is_zero() { 0.0 } else { left.div_duration_f64(total) as f32 };
        let low = matches!(state, State::Running | State::Paused) && left * 5 <= total;
        View { secs, fraction, state, low, final_time: None, alerting: false }
    }

    /// How long until the view changes by itself. `None` means no timer is needed.
    pub fn next_change(&self, now: Duration) -> Option<Duration> {
        const SECOND: Duration = Duration::from_secs(1);
        match self.phase {
            Phase::Ready { .. } | Phase::Paused { .. } => None,
            Phase::TimeUp { since } => Some((since + self.alert).saturating_sub(now)),
            Phase::Running { .. } => {
                let used = self.used(now);
                let part = |d: Duration| Duration::from_nanos(d.subsec_nanos().into());
                if self.mode == Mode::Stopwatch {
                    let second = SECOND - part(used);
                    let over = self.alert_since.map(|t| (t + self.alert_length()).saturating_sub(now));
                    return Some(over.map_or(second, |o| second.min(o)));
                }
                let left = self.run.saturating_sub(used);
                let p = part(left);
                Some(if p.is_zero() { SECOND.min(left) } else { p })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(n: f64) -> Duration {
        Duration::from_secs_f64(n)
    }

    /// A running timer started at `at`, with a 2 second alert.
    fn timer(secs: f64, at: f64) -> Engine {
        let mut e = Engine::new(Mode::Timer, s(secs), s(2.0));
        assert_eq!(e.apply(Action::Start, s(at)), Ok(None));
        e
    }

    #[test]
    fn counts_down_rounding_up() {
        let e = timer(1500.0, 100.0);
        assert_eq!(e.view(s(100.0)).secs, 1500);
        assert_eq!(e.view(s(100.5)).secs, 1500);
        assert_eq!(e.view(s(101.0)).secs, 1499);
        assert_eq!(e.view(s(100.0)).fraction, 1.0);
        assert_eq!(e.view(s(850.0)).fraction, 0.5);
    }

    #[test]
    fn pause_keeps_time() {
        let mut e = timer(60.0, 0.0);
        e.apply(Action::Pause, s(10.0)).unwrap();
        assert_eq!(e.view(s(500.0)).secs, 50);
        assert_eq!(e.view(s(500.0)).state, State::Paused);
        e.apply(Action::Resume, s(500.0)).unwrap();
        assert_eq!(e.view(s(501.0)).secs, 49);
    }

    #[test]
    fn a_running_timer_gets_more_time_or_less() {
        let mut e = timer(600.0, 0.0);
        assert!(e.shift(60, s(100.0)));
        assert_eq!((e.view(s(100.0)).secs, e.view(s(100.0)).state), (560, State::Running));
        e.apply(Action::Pause, s(110.0)).unwrap();
        assert!(e.shift(-300, s(200.0)));
        assert_eq!(e.view(s(200.0)).secs, 250, "also while it is paused");
        assert!(!e.shift(-250, s(200.0)), "it never ends by that");
        assert_eq!(e.view(s(200.0)).secs, 250);
        assert!(!e.shift(400_000, s(200.0)));
        e.apply(Action::Restart, s(300.0)).unwrap();
        assert_eq!(e.view(s(300.0)).secs, 600, "the next run has its own length");
        assert!(!e.shift(60, s(900.0)), "it is over, which must be told first");
        let mut e = Engine::new(Mode::Timer, s(60.0), s(2.0));
        assert!(!e.shift(60, s(0.0)), "nothing runs");
    }

    #[test]
    fn a_stopwatch_is_put_forward_and_back_without_an_alert() {
        let mut e = Engine::new(Mode::Stopwatch, s(60.0), s(2.0));
        e.apply(Action::Start, s(0.0)).unwrap();
        assert!(e.shift(150, s(10.0)));
        assert_eq!((e.view(s(10.0)).secs, e.tick(s(10.0))), (160, None));
        assert_eq!(e.tick(s(30.0)), Some(Event::Interval), "at three minutes");
        assert!(e.shift(-60, s(35.0)));
        assert!(!e.shift(-600, s(35.0)), "not below zero");
        assert_eq!(e.view(s(35.0)).secs, 125);
    }

    #[test]
    fn restart_begins_again() {
        let mut e = timer(60.0, 0.0);
        e.apply(Action::Restart, s(30.0)).unwrap();
        assert_eq!((e.view(s(30.0)).secs, e.view(s(30.0)).state), (60, State::Running));
        e.apply(Action::Pause, s(40.0)).unwrap();
        e.apply(Action::Restart, s(41.0)).unwrap();
        assert_eq!((e.view(s(41.0)).secs, e.view(s(41.0)).state), (60, State::Running));
    }

    #[test]
    fn time_up_then_ready() {
        let mut e = timer(5.0, 0.0);
        assert_eq!(e.tick(s(4.9)), None);
        assert_eq!(e.tick(s(5.0)), Some(Event::TimeUp));
        assert_eq!((e.view(s(5.0)).secs, e.view(s(5.0)).state), (0, State::TimeUp));
        assert_eq!(e.tick(s(6.9)), None);
        assert_eq!(e.tick(s(7.0)), Some(Event::AlertOver));
        assert_eq!((e.view(s(7.0)).secs, e.view(s(7.0)).state), (5, State::Ready));
    }

    #[test]
    fn a_repeating_timer_begins_again_after_its_alert() {
        let mut e = timer(5.0, 0.0);
        e.set_repeats(true);
        for at in [5.0, 12.0] {
            assert_eq!(e.tick(s(at)), Some(Event::TimeUp));
            assert_eq!(e.view(s(at)).state, State::TimeUp);
            assert_eq!(e.tick(s(at + 2.0)), Some(Event::AlertOver));
            assert_eq!((e.view(s(at + 2.0)).secs, e.view(s(at + 2.0)).state), (5, State::Running));
        }
        // A new length counts from the next run, and the choice at once.
        e.set_duration(s(8.0));
        e.tick(s(19.0));
        e.tick(s(21.0));
        assert_eq!(e.view(s(21.0)).secs, 8);
        e.set_repeats(false);
        e.tick(s(29.0));
        e.tick(s(31.0));
        assert_eq!(e.view(s(31.0)).state, State::Ready);
    }

    #[test]
    fn stop_ends_a_repeating_timer() {
        for at in [3.0, 6.0] {
            let mut e = timer(5.0, 0.0);
            e.set_repeats(true);
            e.tick(s(at));
            assert_eq!(e.apply(Action::Stop, s(at)), Ok(None));
            assert_eq!((e.tick(s(60.0)), e.view(s(60.0)).state), (None, State::Ready));
        }
    }

    #[test]
    fn a_single_run_does_not_repeat() {
        let mut e = timer(5.0, 0.0);
        e.set_repeats(true);
        e.run_once();
        e.tick(s(5.0));
        e.tick(s(7.0));
        assert_eq!(e.view(s(7.0)).state, State::Ready);
        e.apply(Action::Start, s(8.0)).unwrap();
        assert!(e.will_repeat(), "the next one does");
    }

    #[test]
    fn sleep_past_the_end() {
        let mut e = timer(5.0, 0.0);
        assert_eq!(e.tick(s(9000.0)), Some(Event::TimeUp));
        assert_eq!(e.tick(s(9001.9)), None);
        assert_eq!(e.tick(s(9002.0)), Some(Event::AlertOver));
    }

    #[test]
    fn pause_at_the_end_still_alerts() {
        for a in [Action::Pause, Action::Stop] {
            let mut e = timer(5.0, 0.0);
            assert_eq!(e.apply(a, s(5.0)), Ok(Some(Event::TimeUp)));
            assert_eq!(e.view(s(5.0)).state, State::TimeUp);
        }
    }

    #[test]
    fn stop_ends_the_alert() {
        let mut e = timer(5.0, 0.0);
        e.tick(s(5.0));
        assert_eq!(e.apply(Action::Stop, s(5.5)), Ok(None));
        assert_eq!((e.view(s(5.5)).secs, e.view(s(5.5)).state), (5, State::Ready));
        assert_eq!(e.next_change(s(5.5)), None);
        assert_eq!(e.apply(Action::Stop, s(5.6)), Err(Refused::AlreadyStopped));
    }

    #[test]
    fn low_in_last_fifth() {
        let e = timer(100.0, 0.0);
        assert!(!e.view(s(79.9)).low);
        assert!(e.view(s(80.0)).low);
    }

    #[test]
    fn refusals() {
        use Refused::*;
        let mut e = Engine::new(Mode::Timer, s(60.0), s(2.0));
        assert_eq!(e.apply(Action::Pause, s(0.0)), Err(NothingToPause));
        assert_eq!(e.apply(Action::Stop, s(0.0)), Err(AlreadyStopped));
        assert_eq!(e.apply(Action::Resume, s(0.0)), Err(NothingToResume));
        e.apply(Action::Start, s(0.0)).unwrap();
        assert_eq!(e.apply(Action::Start, s(1.0)), Err(AlreadyRunning));
        assert_eq!(e.apply(Action::Resume, s(1.0)), Err(AlreadyRunning));
        e.apply(Action::Pause, s(1.0)).unwrap();
        assert_eq!(e.apply(Action::Pause, s(2.0)), Err(NothingToPause));
    }

    #[test]
    fn start_during_alert() {
        let mut e = timer(5.0, 0.0);
        e.tick(s(5.0));
        assert_eq!(e.apply(Action::Start, s(6.0)), Ok(None));
        assert_eq!((e.view(s(6.0)).secs, e.view(s(6.0)).state), (5, State::Running));
        assert_eq!(e.tick(s(7.0)), None);
    }

    #[test]
    fn new_duration_waits() {
        let mut e = timer(10.0, 0.0);
        e.set_duration(s(60.0));
        assert_eq!(e.view(s(1.0)).secs, 9);
        assert_eq!(e.tick(s(10.0)), Some(Event::TimeUp));
        e.tick(s(12.0));
        e.apply(Action::Start, s(20.0)).unwrap();
        assert_eq!(e.view(s(20.0)).secs, 60);
    }

    #[test]
    fn stopwatch() {
        let mut e = Engine::new(Mode::Stopwatch, s(1500.0), s(2.0));
        e.apply(Action::Start, s(0.0)).unwrap();
        assert_eq!(e.view(s(0.0)).secs, 0);
        assert_eq!(e.view(s(61.9)).secs, 61);
        assert_eq!(e.view(s(30.0)).fraction, 0.5);
        assert_eq!(e.view(s(90.0)).fraction, 0.5);
        assert!(!e.view(s(58.0)).low);
        assert_eq!(e.view(s(100_000.0)).state, State::Running);
        e.apply(Action::Restart, s(0.0)).unwrap();
        e.apply(Action::Stop, s(75.0)).unwrap();
        let v = e.view(s(200.0));
        assert_eq!((v.state, v.secs, v.final_time), (State::Ready, 75, Some(75)));
        e.apply(Action::Start, s(300.0)).unwrap();
        let v = e.view(s(300.0));
        assert_eq!((v.secs, v.final_time), (0, None));
    }

    #[test]
    fn sleeps_between_changes() {
        let mut e = Engine::new(Mode::Timer, s(60.0), s(2.0));
        assert_eq!(e.next_change(s(0.0)), None);
        e.apply(Action::Start, s(100.0)).unwrap();
        assert_eq!(e.next_change(s(100.25)), Some(s(0.75)));
        e.apply(Action::Pause, s(101.0)).unwrap();
        assert_eq!(e.next_change(s(102.0)), None);
        let mut e = timer(5.0, 0.0);
        e.tick(s(5.0));
        assert_eq!(e.next_change(s(5.5)), Some(s(1.5)));
    }

    #[test]
    fn start_or_pause_follows_the_state() {
        let mut e = Engine::new(Mode::Timer, s(60.0), s(2.0));
        for (at, want) in [(0.0, State::Running), (1.0, State::Paused), (2.0, State::Running)] {
            e.start_or_pause(s(at)).unwrap();
            assert_eq!(e.view(s(at)).state, want);
        }
    }

    #[test]
    fn run_length_belongs_to_the_current_run() {
        let mut e = timer(1500.0, 0.0);
        e.set_duration(s(60.0));
        assert_eq!(e.run_length(), s(1500.0));
        e.apply(Action::Stop, s(1.0)).unwrap();
        assert_eq!(e.run_length(), s(60.0));
    }

    /// A running stopwatch that alerts every `every` seconds, for `alert` seconds.
    fn alerting(every: f64, alert: f64) -> Engine {
        let mut e = Engine::new(Mode::Stopwatch, s(1500.0), s(alert));
        e.set_every(s(every), s(0.0));
        e.apply(Action::Start, s(0.0)).unwrap();
        e
    }

    #[test]
    fn a_stopwatch_alerts_at_every_interval_and_goes_on() {
        let mut e = alerting(10.0, 2.0);
        assert_eq!(e.tick(s(9.9)), None);
        assert!((e.view(s(5.0)).fraction - 0.5).abs() < 1e-6);
        for n in 1..=3 {
            let at = f64::from(n) * 10.0;
            assert_eq!(e.tick(s(at)), Some(Event::Interval));
            assert_eq!(e.tick(s(at + 0.1)), None);
            let v = e.view(s(at + 1.0));
            assert_eq!((v.secs, v.state, v.alerting), (at as u64 + 1, State::Running, true));
            assert_eq!(e.tick(s(at + 2.0)), Some(Event::AlertOver));
            assert!(!e.view(s(at + 2.0)).alerting);
        }
    }

    #[test]
    fn a_long_alert_ends_before_the_next_interval() {
        let mut e = alerting(3.0, 30.0);
        assert_eq!(e.tick(s(3.0)), Some(Event::Interval));
        assert_eq!(e.alert_length(), s(3.0));
        assert_eq!(e.tick(s(5.9)), None);
        assert_eq!(e.tick(s(6.0)), Some(Event::Interval));
        assert!(e.view(s(6.0)).alerting);
    }

    #[test]
    fn missed_intervals_give_one_alert() {
        // The computer slept through six of them.
        let mut e = alerting(10.0, 2.0);
        assert_eq!(e.tick(s(65.0)), Some(Event::Interval));
        assert_eq!(e.tick(s(66.0)), None);
        assert_eq!(e.tick(s(67.0)), Some(Event::AlertOver));
        assert_eq!(e.tick(s(70.0)), Some(Event::Interval));
    }

    #[test]
    fn pausing_stopping_and_restarting_end_the_alert() {
        for a in [Action::Pause, Action::Stop, Action::Restart] {
            let mut e = alerting(10.0, 5.0);
            e.tick(s(10.0));
            assert_eq!(e.apply(a, s(11.0)), Ok(None));
            assert!(!e.view(s(11.0)).alerting, "{a:?}");
        }
        // After a pause the next alert counts only running time.
        let mut e = alerting(10.0, 2.0);
        e.apply(Action::Pause, s(4.0)).unwrap();
        assert_eq!(e.tick(s(500.0)), None);
        e.apply(Action::Resume, s(500.0)).unwrap();
        assert_eq!(e.tick(s(505.9)), None);
        assert_eq!(e.tick(s(506.0)), Some(Event::Interval));
        // A restart begins a new count.
        e.apply(Action::Restart, s(507.0)).unwrap();
        assert_eq!(e.tick(s(516.9)), None);
        assert_eq!(e.tick(s(517.0)), Some(Event::Interval));
    }

    #[test]
    fn an_action_at_the_very_moment_does_not_lose_the_alert() {
        let mut e = alerting(10.0, 2.0);
        assert_eq!(e.apply(Action::Start, s(10.0)), Ok(Some(Event::Interval)));
        let mut e = alerting(10.0, 2.0);
        // The user is there and stops it: nothing needs to sound.
        assert_eq!(e.apply(Action::Pause, s(10.0)), Ok(None));
        assert!(!e.view(s(10.0)).alerting);
    }

    #[test]
    fn a_new_interval_applies_at_once_without_a_false_alert() {
        let mut e = alerting(60.0, 2.0);
        e.set_every(s(10.0), s(0.0));
        assert_eq!(e.tick(s(0.5)), None);
        let mut e = alerting(60.0, 2.0);
        assert_eq!(e.tick(s(35.0)), None);
        e.set_every(s(10.0), s(35.0));
        assert_eq!(e.tick(s(35.0)), None);
        assert_eq!(e.tick(s(40.0)), Some(Event::Interval));
        // Zero would mean alerts without end.
        e.set_every(Duration::ZERO, s(41.0));
        assert_eq!(e.tick(s(41.5)), Some(Event::AlertOver));
        assert!(e.view(s(41.5)).fraction.is_finite());
        assert!(e.next_change(s(41.5)).is_some_and(|d| d > Duration::ZERO));
    }

    #[test]
    fn a_timer_ignores_the_interval() {
        let mut e = Engine::new(Mode::Timer, s(100.0), s(2.0));
        e.set_every(s(10.0), s(0.0));
        e.apply(Action::Start, s(0.0)).unwrap();
        assert_eq!(e.tick(s(50.0)), None);
        assert!(!e.view(s(50.0)).alerting);
    }

    #[test]
    fn the_end_of_the_alert_is_never_missed() {
        let mut e = alerting(10.0, 2.0);
        e.tick(s(10.3));
        assert_eq!(e.next_change(s(12.1)), Some(s(12.3) - s(12.1)));
    }
}
