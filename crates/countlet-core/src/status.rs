//! The live status shown at the top of the panel and the settings window.

use crate::{
    engine::{Mode, State, View},
    format::time_text,
    report::length,
    settings::{Pause, Tracks},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub title: String,
    pub detail: String,
    /// "16:42 left" or the time of the stopwatch, for whoever shows no digits. Empty when nothing is under way.
    pub time: String,
    /// What is not as usual: TickLet is hidden.
    pub aside: &'static str,
    /// "Tracking off", if it is.
    pub tracking: String,
}

/// How things are around the timer.
#[derive(Debug, Clone, Default)]
pub struct Around {
    /// TickLet is a disc, which has no digits.
    pub disc: bool,
    pub hidden: bool,
    /// Do not disturb is on for the whole computer.
    pub quiet: bool,
    /// From `tracking_text`.
    pub tracking: String,
}

/// "Tracking off", or until when. Nothing while it is on.
pub fn tracking_text(t: Tracks, wall: i64, local_secs_of_day: u32) -> String {
    match t {
        Tracks::On => String::new(),
        Tracks::Off(None) => "Tracking off".into(),
        Tracks::Off(Some(p)) => format!("Tracking off {}", pause_text(p, wall, local_secs_of_day)),
    }
}

/// "until 7:45 PM" or "until restart".
pub fn pause_text(p: Pause, wall: i64, local_secs_of_day: u32) -> String {
    match p {
        Pause::Until(end) => until_text(end.saturating_sub(wall).max(0) as u64 / 1000, local_secs_of_day),
        Pause::Restart => "until restart".into(),
    }
}

/// What stands beside TickLet. The pill shows the time itself, so the title says it only beside the disc.
/// `run_secs` is the length of the current run, or of the next one when ready, or the stopwatch's interval.
/// `local_secs_of_day` is the clock on the wall, used only to say when the timer ends.
///
/// The line below it gets shorter when there is more to say, so that nothing is cut.
pub fn status(v: &View, mode: Mode, run_secs: u32, local_secs_of_day: u32, around: &Around) -> Status {
    let words = around.disc || around.hidden;
    let more = around.hidden || !around.tracking.is_empty();
    let time = time_text(v.secs);
    let time = if time.unit.is_empty() { time.digits } else { format!("{} {}", time.digits, time.unit) };
    let time = if mode == Mode::Timer { format!("{time} left") } else { time };
    let setup = match mode {
        Mode::Timer if more => length_text(run_secs),
        Mode::Stopwatch if more => format!("Alert {}", every_text(run_secs)),
        Mode::Timer => format!("Timer, set to {}", length_text(run_secs)),
        Mode::Stopwatch => format!("Stopwatch, alert {}", every_text(run_secs)),
    };
    let going = |word: &str| if words { time.clone() } else { word.to_owned() };
    let (title, detail) = match v.state {
        State::Ready if v.final_time.is_some() => (going("Stopped"), "Stopwatch stopped".into()),
        State::Ready => ("Ready to start".into(), setup),
        State::Running if mode == Mode::Timer => {
            let end = clock_text(u64::from(local_secs_of_day) + v.secs);
            (going("Running"), if more { format!("Ends at {end}") } else { format!("{setup}. Ends at {end}") })
        }
        State::Running => (going("Running"), setup),
        State::Paused => (going("Paused"), if words { format!("{setup}, paused") } else { setup }),
        State::TimeUp => ("Time is up".into(), format!("{} finished", length_text(run_secs))),
    };
    let under_way = matches!(v.state, State::Running | State::Paused);
    let rests = v.state == State::Ready && around.quiet && !around.tracking.is_empty();
    let detail = if rests { "Do not disturb".into() } else { detail };
    Status {
        title,
        detail,
        time: if under_way { time } else { String::new() },
        aside: if around.hidden { "TickLet hidden" } else { "" },
        tracking: around.tracking.clone(),
    }
}

/// "40 minutes", or "1:30:45" when it is not a round number.
pub fn length_text(secs: u32) -> String {
    let named = |n: u32, unit: &str| format!("{n} {unit}{}", if n == 1 { "" } else { "s" });
    match (secs / 3600, secs / 60 % 60, secs % 60) {
        (0, 0, s) => named(s, "second"),
        (0, m, 0) => named(m, "minute"),
        (h, 0, 0) => named(h, "hour"),
        _ => time_text(secs.into()).digits,
    }
}

/// "40 min", for a card with little room.
pub fn short_length(secs: u32) -> String {
    match (secs / 3600, secs / 60 % 60, secs % 60) {
        (0, 0, s) => format!("{s} sec"),
        (0, m, 0) => format!("{m} min"),
        (h, 0, 0) => format!("{h} h"),
        (h, m, 0) => format!("{h} h {m} min"),
        _ => time_text(secs.into()).digits,
    }
}

/// "15 min 10 s" with less and less room: "15m 10s", then "15m". Nothing for a text that is no length of time.
pub fn squeezed(text: &str) -> Vec<String> {
    let words: Vec<_> = text.split(' ').collect();
    let part = |p: &[&str]| match *p {
        [n, unit] if n.parse::<u32>().is_ok() => {
            ["h", "min", "sec", "s"].contains(&unit).then(|| format!("{n}{}", &unit[..1]))
        }
        _ => None,
    };
    let Some(mut parts) = words.chunks(2).map(part).collect::<Option<Vec<_>>>() else { return Vec::new() };
    let mut all = vec![parts.join(" ")];
    while parts.len() > 1 {
        parts.pop();
        all.push(parts.join(" "));
    }
    all
}

/// "every 5 minutes", or "every minute" for a single one.
fn every_text(secs: u32) -> String {
    let length = length_text(secs);
    format!("every {}", length.strip_prefix("1 ").unwrap_or(&length))
}

/// What the usage page says about today.
pub fn recorded_text(ms: i64, visits: u32) -> String {
    let time = if ms < 60_000 { "under a minute".into() } else { length(ms) };
    match visits {
        0 => "No usage recorded today".into(),
        n => format!("Recorded today: {time}, {}", crate::report::visits(n)),
    }
}

/// "until 7:45 PM". `left` is in seconds, and at most a day.
pub fn until_text(left: u64, local_secs_of_day: u32) -> String {
    let end = u64::from(local_secs_of_day) + left;
    // The clock has moved on a little since it was set to end at midnight.
    if (24 * 3600 - 60..=24 * 3600).contains(&end) {
        "until tomorrow".into()
    } else {
        format!("until {}", clock_text(end))
    }
}

/// The time on the clock, such as "5:29 PM".
pub fn clock_text(secs: u64) -> String {
    let minutes = secs / 60 % (24 * 60);
    let (h, m) = (minutes / 60, minutes % 60);
    let half = if h < 12 { "AM" } else { "PM" };
    format!("{}:{m:02} {half}", (h + 11) % 12 + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_recorded_today() {
        for (secs, visits, want) in [
            (0, 0, "No usage recorded today"),
            (59, 1, "Recorded today: under a minute, 1 visit"),
            (60, 2, "Recorded today: 1 min, 2 visits"),
            (3600, 2, "Recorded today: 1 h 0 min, 2 visits"),
            (11_520, 48, "Recorded today: 3 h 12 min, 48 visits"),
        ] {
            assert_eq!(recorded_text(secs * 1000, visits), want);
        }
    }

    #[test]
    fn a_length_of_time_with_little_room() {
        assert_eq!(squeezed("1 h 15 min 10 s"), ["1h 15m 10s", "1h 15m", "1h"]);
        assert_eq!(squeezed("20 sec"), ["20s"]);
        for other in ["", "Time for a break?", "15", "x min", "15 apples"] {
            assert!(squeezed(other).is_empty(), "{other}");
        }
    }

    #[test]
    fn how_long_the_pause_lasts() {
        assert_eq!(until_text(3600, 16 * 3600 + 29 * 60), "until 5:29 PM");
        assert_eq!(until_text(3600, 23 * 3600), "until tomorrow");
        assert_eq!(until_text(3590, 23 * 3600), "until tomorrow");
        assert_eq!(until_text(3 * 3600, 23 * 3600), "until 2:00 AM", "past midnight");
    }

    const NOON: u32 = 12 * 3600;

    fn view(state: State, secs: u64) -> View {
        View { secs, fraction: 0.5, state, low: false, final_time: None, alerting: false }
    }

    /// The title beside the pill, the one beside the disc, and the detail beside the pill.
    fn check(v: View, mode: Mode, run_secs: u32, clock: u32, want: [&str; 3]) {
        let [pill, disc] = [false, true].map(|disc| status(&v, mode, run_secs, clock, &Around { disc, ..Default::default() }));
        assert_eq!([pill.title.as_str(), disc.title.as_str(), pill.detail.as_str()], want);
        let under_way = matches!(v.state, State::Running | State::Paused);
        assert_eq!(pill.time, if under_way { want[1] } else { "" }, "the menu shows only what is under way");
    }

    #[test]
    fn tracking_off_is_said_beside_the_timer() {
        let text = |t| tracking_text(t, 0, 16 * 3600);
        assert_eq!(text(Tracks::On), "", "nothing is said while it is on");
        assert_eq!(text(Tracks::Off(None)), "Tracking off");
        assert_eq!(text(Tracks::Off(Some(Pause::Until(1_800_000)))), "Tracking off until 4:30 PM");
        assert_eq!(text(Tracks::Off(Some(Pause::Restart))), "Tracking off until restart");
        let off = Around { tracking: text(Tracks::Off(None)), ..Default::default() };
        let of = |state, mode, around: &Around| {
            let s = status(&view(state, 600), mode, 1500, NOON, around);
            (s.title, s.detail, s.aside, s.tracking)
        };
        let want = |a: &str, b: &str, c, d: &str| (a.to_owned(), b.to_owned(), c, d.to_owned());
        assert_eq!(of(State::Running, Mode::Timer, &off), want("Running", "Ends at 12:10 PM", "", "Tracking off"));
        assert_eq!(of(State::Ready, Mode::Timer, &off), want("Ready to start", "25 minutes", "", "Tracking off"));
        assert_eq!(of(State::Running, Mode::Stopwatch, &off), want("Running", "Alert every 25 minutes", "", "Tracking off"));
        let quiet = Around { quiet: true, ..off };
        assert_eq!(of(State::Ready, Mode::Timer, &quiet), want("Ready to start", "Do not disturb", "", "Tracking off"));
        assert_eq!(of(State::Running, Mode::Timer, &quiet).1, "Ends at 12:10 PM");
    }

    #[test]
    fn without_ticklet_the_title_says_the_time() {
        let hidden = Around { hidden: true, ..Default::default() };
        let s = status(&view(State::Running, 1040), Mode::Timer, 1500, NOON, &hidden);
        assert_eq!((s.title.as_str(), s.detail.as_str(), s.aside), ("17:20 left", "Ends at 12:17 PM", "TickLet hidden"));
    }

    #[test]
    fn running_timer_says_when_it_ends() {
        use {Mode::Timer, State::Running};
        let five = 17 * 3600 + 5 * 60 + 2;
        check(view(Running, 1458), Timer, 2400, five, ["Running", "24:18 left", "Timer, set to 40 minutes. Ends at 5:29 PM"]);
        check(view(Running, 45), Timer, 60, NOON, ["Running", "45 sec left", "Timer, set to 1 minute. Ends at 12:00 PM"]);
        let late = 23 * 3600 + 30 * 60;
        check(view(Running, 3600), Timer, 3600, late, ["Running", "1:00:00 left", "Timer, set to 1 hour. Ends at 12:30 AM"]);
    }

    #[test]
    fn paused_timer() {
        let v = view(State::Paused, 1458);
        check(v, Mode::Timer, 2400, NOON, ["Paused", "24:18 left", "Timer, set to 40 minutes"]);
        assert_eq!(status(&v, Mode::Timer, 2400, NOON, &Around { disc: true, ..Default::default() }).detail, "Timer, set to 40 minutes, paused");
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
            let ready = ["Ready to start", "Ready to start", &format!("Timer, set to {text}")];
            check(view(State::Ready, secs.into()), Mode::Timer, secs, NOON, ready);
        }
    }

    #[test]
    fn short_lengths() {
        let texts = [30, 2400, 7200, 5400, 90].map(short_length);
        assert_eq!(texts, ["30 sec", "40 min", "2 h", "1 h 30 min", "1:30"]);
    }

    #[test]
    fn time_up() {
        check(view(State::TimeUp, 0), Mode::Timer, 1500, NOON, ["Time is up", "Time is up", "25 minutes finished"]);
    }

    #[test]
    fn stopwatch() {
        use Mode::Stopwatch;
        check(view(State::Running, 75), Stopwatch, 300, NOON, ["Running", "1:15", "Stopwatch, alert every 5 minutes"]);
        check(view(State::Paused, 75), Stopwatch, 60, NOON, ["Paused", "1:15", "Stopwatch, alert every minute"]);
        let stopped = View { final_time: Some(75), ..view(State::Ready, 75) };
        check(stopped, Stopwatch, 60, NOON, ["Stopped", "1:15", "Stopwatch stopped"]);
        check(view(State::Ready, 0), Stopwatch, 90, NOON, ["Ready to start", "Ready to start", "Stopwatch, alert every 1:30"]);
    }
}
