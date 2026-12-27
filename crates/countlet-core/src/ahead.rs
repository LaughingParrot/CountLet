//! TickLet can count down to the next reminder, in the place of the timer or stopwatch.

use crate::{
    engine::{State, View},
    format::time_text,
    settings::Settings,
    status::{clock_text, length_text, Around, Status},
};
use serde::{Deserialize, Serialize};

/// What TickLet shows while no timer or stopwatch runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Shows {
    /// The timer or the stopwatch itself.
    #[default]
    Own,
    /// The next step of the regular reminder in the app in front.
    Regular,
    Break,
}

/// In so many milliseconds each reminder comes. Nothing while its time stands still.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Ahead {
    pub regular: Option<i64>,
    pub rest: Option<i64>,
}

/// Why there is nothing to count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lacks {
    Tracking,
    Reminder,
}

/// The reminder that TickLet counts down to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    pub shows: Shows,
    /// The time between two of them, in seconds.
    pub each: u32,
    pub lacks: Option<Lacks>,
}

impl Shows {
    /// Said when somebody wants to start or stop it.
    pub fn refusal(self) -> &'static str {
        if self == Shows::Break { "This counts down to your break" } else { "This counts down to your reminder" }
    }
}

impl Target {
    /// Nothing if TickLet shows the timer or stopwatch.
    pub fn of(s: &Settings, wall: i64) -> Option<Target> {
        let (usage, health) = s.to_watch(wall);
        let (each, on) = match s.shows {
            Shows::Own => return None,
            Shows::Regular => (health.regular_secs, health.regular_on),
            Shows::Break => (u32::from(health.break_mins) * 60, health.break_on),
        };
        let lacks = if !usage.runs_at(wall) {
            Some(Lacks::Tracking)
        } else {
            (!(health.on && on)).then_some(Lacks::Reminder)
        };
        Some(Target { shows: s.shows, each, lacks })
    }

    /// `left` is in milliseconds. `last` is what was left when the time began to stand still.
    pub fn view(&self, left: Option<u64>, last: Option<u64>) -> View {
        let (state, ms) = match (left, last) {
            _ if self.lacks.is_some() => (State::Ready, None),
            (Some(ms), _) => (State::Running, Some(ms)),
            (None, Some(ms)) => (State::Paused, Some(ms)),
            (None, None) => (State::Ready, None),
        };
        let whole = u64::from(self.each) * 1000;
        // "In 10 minutes" can be longer than the time between two of them.
        let ms = ms.unwrap_or(whole);
        let fraction = if whole == 0 { 0.0 } else { (ms as f32 / whole as f32).min(1.0) };
        View { secs: ms.div_ceil(1000), fraction, state, low: state != State::Ready && ms * 5 <= whole, final_time: None, alerting: false }
    }

    pub fn status(&self, v: &View, local_secs_of_day: u32, around: &Around) -> Status {
        let (name, off) = match self.shows {
            Shows::Break => ("Next break", "Break reminders are off"),
            _ => ("Next reminder", "Regular reminders are off"),
        };
        let time = time_text(v.secs);
        let time = format!("{} {}", time.digits, time.unit).trim_end().to_owned() + " left";
        let every = format!("Every {}", length_text(self.each));
        let detail = match (self.lacks, v.state) {
            (Some(Lacks::Tracking), _) => "Needs usage tracking".into(),
            (Some(Lacks::Reminder), _) => off.into(),
            (_, State::Running) if v.secs == 0 => "Comes at a good moment".into(),
            (_, State::Running) => format!("{every}. At {}", clock_text(u64::from(local_secs_of_day) + v.secs)),
            _ if self.shows == Shows::Break => format!("{every}. Waits until you are back"),
            _ => format!("{every}. Waits for an app that counts"),
        };
        let under_way = matches!(v.state, State::Running | State::Paused);
        Status {
            title: if under_way && (around.disc || around.hidden) { time.clone() } else { name.into() },
            detail,
            time: if under_way { time } else { String::new() },
            aside: if around.hidden { "TickLet hidden" } else { "" },
            tracking: around.tracking.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BREAK: Target = Target { shows: Shows::Break, each: 3000, lacks: None };

    #[test]
    fn what_ticklet_shows_on_the_way_to_a_break() {
        let v = BREAK.view(Some(1_499_001), None);
        assert_eq!((v.secs, v.state, v.low), (1500, State::Running, false));
        assert!((v.fraction - 0.5).abs() < 0.01);
        assert!(BREAK.view(Some(600_000), None).low, "the last fifth is red, like a timer");
        // Longer than usual, because the user has asked for more time.
        assert_eq!(BREAK.view(Some(9_000_000), None).fraction, 1.0);
        let waits = BREAK.view(None, Some(61_000));
        assert_eq!((waits.secs, waits.state), (61, State::Paused));
        assert_eq!((BREAK.view(None, None).secs, BREAK.view(None, None).state), (3000, State::Ready));
        let off = Target { lacks: Some(Lacks::Reminder), ..BREAK };
        assert_eq!((off.view(Some(5000), Some(5000)).secs, off.view(Some(5000), None).state), (3000, State::Ready));
    }

    #[test]
    fn what_is_said_beside_it() {
        let say = |t: Target, left, last, disc| {
            let s = t.status(&t.view(left, last), 10 * 3600, &Around { disc, ..Default::default() });
            (s.title, s.detail)
        };
        let is = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        assert_eq!(say(BREAK, Some(1_500_000), None, false), is("Next break", "Every 50 minutes. At 10:25 AM"));
        assert_eq!(say(BREAK, Some(1_500_000), None, true).0, "25:00 left");
        assert_eq!(say(BREAK, Some(0), None, false).1, "Comes at a good moment");
        assert_eq!(say(BREAK, None, Some(5000), false).1, "Every 50 minutes. Waits until you are back");
        let regular = Target { shows: Shows::Regular, each: 1800, lacks: None };
        assert_eq!(say(regular, None, None, false), is("Next reminder", "Every 30 minutes. Waits for an app that counts"));
        assert_eq!(say(Target { lacks: Some(Lacks::Reminder), ..regular }, None, None, false).1, "Regular reminders are off");
        assert_eq!(say(Target { lacks: Some(Lacks::Tracking), ..BREAK }, None, None, true), is("Next break", "Needs usage tracking"));
    }

    #[test]
    fn what_it_needs() {
        let mut s = Settings::default();
        assert_eq!(Target::of(&s, 0), None);
        s.shows = Shows::Break;
        assert_eq!(Target::of(&s, 0).unwrap().lacks, Some(Lacks::Tracking));
        s.usage.on = true;
        s.health.on = true;
        assert_eq!(Target::of(&s, 0).unwrap().lacks, Some(Lacks::Reminder));
        s.health.break_on = true;
        assert_eq!(Target::of(&s, 0), Some(Target { shows: Shows::Break, each: 3000, lacks: None }));
        s.shows = Shows::Regular;
        assert_eq!(Target::of(&s, 0).unwrap().lacks, Some(Lacks::Reminder), "each has its own switch");
        s.health.regular_on = true;
        assert_eq!(Target::of(&s, 0), Some(Target { shows: Shows::Regular, each: 1800, lacks: None }));
    }
}
