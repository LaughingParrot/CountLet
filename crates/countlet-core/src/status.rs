//! The live status shown at the top of the panel and the settings window.

use crate::{
    engine::{Mode, State, View},
    format::time_text,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub title: String,
    pub detail: String,
    /// For the narrow quick panel.
    pub short_detail: String,
}

/// `run_secs` is the length of the current run, or of the next one when ready, or the stopwatch's interval.
/// `local_secs_of_day` is the clock on the wall, used only to say when the timer ends.
pub fn status(v: &View, mode: Mode, run_secs: u32, local_secs_of_day: u32) -> Status {
    let time = time_text(v.secs);
    let time = if time.unit.is_empty() { time.digits } else { format!("{} {}", time.digits, time.unit) };
    let make = |title: String, detail: String, short: String| Status { title, detail, short_detail: short };
    let same = |title: String, text: String| make(title, text.clone(), text);
    let length = length_text(run_secs);
    match (mode, v.state) {
        (Mode::Timer, State::Ready) => {
            make("Ready to start".into(), format!("Timer set to {length}"), format!("Set to {length}"))
        }
        (Mode::Timer, State::Running) => {
            let end = format!("Ends at {}", clock_text(u64::from(local_secs_of_day) + v.secs));
            make(format!("{time} left"), format!("Timer running, set to {length}. {end}"), end)
        }
        (Mode::Timer, State::Paused) => {
            make(format!("{time} left"), format!("Timer paused, set to {length}"), "Paused".into())
        }
        (_, State::TimeUp) => same("Time is up".into(), format!("{length} finished")),
        (Mode::Stopwatch, State::Running) => {
            let every = every_text(run_secs);
            make(time, format!("Stopwatch running, alert {every}"), format!("Alert {every}"))
        }
        (Mode::Stopwatch, State::Paused) => {
            make(time, format!("Stopwatch paused, alert {}", every_text(run_secs)), "Paused".into())
        }
        (Mode::Stopwatch, State::Ready) if v.final_time.is_some() => same(time, "Stopwatch stopped".into()),
        (Mode::Stopwatch, State::Ready) => {
            let every = every_text(run_secs);
            make(
                "Ready to start".into(),
                format!("Stopwatch starts from zero, alert {every}"),
                format!("Alert {every}"),
            )
        }
    }
}

/// "40 minutes", or "1:30:45" when it is not a round number.
fn length_text(secs: u32) -> String {
    let named = |n: u32, unit: &str| format!("{n} {unit}{}", if n == 1 { "" } else { "s" });
    match (secs / 3600, secs / 60 % 60, secs % 60) {
        (0, 0, s) => named(s, "second"),
        (0, m, 0) => named(m, "minute"),
        (h, 0, 0) => named(h, "hour"),
        _ => time_text(secs.into()).digits,
    }
}

/// "every 5 minutes", or "every minute" for a single one.
fn every_text(secs: u32) -> String {
    let length = length_text(secs);
    format!("every {}", length.strip_prefix("1 ").unwrap_or(&length))
}

fn clock_text(secs: u64) -> String {
    let minutes = secs / 60 % (24 * 60);
    let (h, m) = (minutes / 60, minutes % 60);
    let half = if h < 12 { "AM" } else { "PM" };
    format!("{}:{m:02} {half}", (h + 11) % 12 + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOON: u32 = 12 * 3600;

    fn view(state: State, secs: u64) -> View {
        View { secs, fraction: 0.5, state, low: false, final_time: None, alerting: false }
    }

    fn check(s: Status, title: &str, detail: &str, short: &str) {
        assert_eq!((s.title.as_str(), s.detail.as_str(), s.short_detail.as_str()), (title, detail, short));
    }

    #[test]
    fn running_timer_says_when_it_ends() {
        let s = status(&view(State::Running, 1458), Mode::Timer, 2400, 17 * 3600 + 5 * 60 + 2);
        check(s, "24:18 left", "Timer running, set to 40 minutes. Ends at 5:29 PM", "Ends at 5:29 PM");
        let s = status(&view(State::Running, 45), Mode::Timer, 60, NOON);
        check(s, "45 sec left", "Timer running, set to 1 minute. Ends at 12:00 PM", "Ends at 12:00 PM");
        let s = status(&view(State::Running, 3600), Mode::Timer, 3600, 23 * 3600 + 30 * 60);
        check(s, "1:00:00 left", "Timer running, set to 1 hour. Ends at 12:30 AM", "Ends at 12:30 AM");
    }

    #[test]
    fn paused_timer() {
        let s = status(&view(State::Paused, 1458), Mode::Timer, 2400, NOON);
        check(s, "24:18 left", "Timer paused, set to 40 minutes", "Paused");
    }

    #[test]
    fn ready_timer() {
        for (secs, text) in [
            (1500, "25 minutes"),
            (30, "30 seconds"),
            (1, "1 second"),
            (7200, "2 hours"),
            (5445, "1:30:45"),
            (90, "1:30"),
        ] {
            let s = status(&view(State::Ready, secs.into()), Mode::Timer, secs, NOON);
            check(s, "Ready to start", &format!("Timer set to {text}"), &format!("Set to {text}"));
        }
    }

    #[test]
    fn time_up() {
        let s = status(&view(State::TimeUp, 0), Mode::Timer, 1500, NOON);
        check(s, "Time is up", "25 minutes finished", "25 minutes finished");
    }

    #[test]
    fn stopwatch() {
        let s = status(&view(State::Running, 75), Mode::Stopwatch, 300, NOON);
        check(s, "1:15", "Stopwatch running, alert every 5 minutes", "Alert every 5 minutes");
        let s = status(&view(State::Paused, 75), Mode::Stopwatch, 60, NOON);
        check(s, "1:15", "Stopwatch paused, alert every minute", "Paused");
        let stopped = View { final_time: Some(75), ..view(State::Ready, 75) };
        check(status(&stopped, Mode::Stopwatch, 60, NOON), "1:15", "Stopwatch stopped", "Stopwatch stopped");
        let s = status(&view(State::Ready, 0), Mode::Stopwatch, 90, NOON);
        check(s, "Ready to start", "Stopwatch starts from zero, alert every 1:30", "Alert every 1:30");
    }
}
