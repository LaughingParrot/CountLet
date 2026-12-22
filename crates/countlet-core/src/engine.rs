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
}

type Outcome = Result<Option<Event>, Refused>;

impl Engine {
    pub fn new(mode: Mode, duration: Duration, alert: Duration) -> Self {
        Engine { mode, duration, run: duration, alert, phase: Phase::Ready { final_time: None } }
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

    /// Stops the current run.
    pub fn set_mode(&mut self, m: Mode) {
        if m != self.mode {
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
        self.phase = Phase::Running { since: now, used: Duration::ZERO };
    }

    /// Notices the end of the timer or of the alert.
    pub fn tick(&mut self, now: Duration) -> Option<Event> {
        match self.phase {
            Phase::Running { .. } if self.mode == Mode::Timer && self.used(now) >= self.run => {
                self.phase = Phase::TimeUp { since: now };
                Some(Event::TimeUp)
            }
            Phase::TimeUp { since } if now.saturating_sub(since) >= self.alert => {
                self.phase = Phase::Ready { final_time: None };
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
        Ok(None)
    }

    pub fn start_or_pause(&mut self, now: Duration) -> Outcome {
        let a = match self.phase {
            Phase::Running { .. } => Action::Pause,
            _ => Action::Start,
        };
        self.apply(a, now)
    }

    /// Length of the current run, or of the next one when ready.
    pub fn run_length(&self) -> Duration {
        if matches!(self.phase, Phase::Ready { .. }) {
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
            let fraction = (used.as_secs_f64() % 60.0 / 60.0) as f32;
            return View { secs: used.as_secs(), fraction, state, low: false, final_time };
        }
        let total = if state == State::Ready { self.duration } else { self.run };
        let left = total.saturating_sub(used);
        let secs = left.as_secs() + u64::from(left.subsec_nanos() > 0);
        let fraction = if total.is_zero() { 0.0 } else { left.div_duration_f64(total) as f32 };
        let low = matches!(state, State::Running | State::Paused) && left * 5 <= total;
        View { secs, fraction, state, low, final_time: None }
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
                    return Some(SECOND - part(used));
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
        assert_eq!(e.tick(s(100_000.0)), None);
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
}
