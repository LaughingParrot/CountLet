//! The lines of the diagnostic log. They hold only a time, a version, codes from a fixed list and a number,
//! so nothing about the user, their apps or their websites can get into the log, nor out of it again.

use crate::health::{Component, Problem};
use std::fmt;

/// So long lines are kept.
pub const DAYS: u32 = 14;
/// The oldest half goes when the log is longer than this, in bytes.
pub const LONGEST: usize = 900_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    Opened,
    Closed,
    /// The end before this start was not seen.
    NotClosed,
    Crashed,
    TrackingOn,
    TrackingOff,
    Failed(Problem, i64),
    Works(Problem),
    /// This component is in use from now on, or no longer.
    Started(Component),
    Off(Component),
    /// Everything was looked at, and so many components had a problem.
    Checked(u8),
    Did(Deed),
}

/// What happened, without any detail that could tell something about the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deed {
    TimerStarted,
    TimerPaused,
    TimerStopped,
    TimeUp,
    Shown,
    Hidden,
    Moved,
    Alerted,
    BreakStarted,
    BreakEnded,
    FocusStarted,
    FocusEnded,
    ShortcutUsed,
    TimerSet,
    LookSet,
    AlertsSet,
    ShortcutsSet,
    ClicksSet,
    PlaceSet,
    UsageSet,
    HealthSet,
    FocusSet,
    UpdatesSet,
    Asleep,
    Awake,
    Locked,
    Unlocked,
    BrowserConnected,
    BrowserLost,
    UpdateLooked,
    UpdateStarted,
}

const DEEDS: [(Deed, &str, &str); 31] = [
    (Deed::TimerStarted, "TIMER-STARTED", "Timer or stopwatch started"),
    (Deed::TimerPaused, "TIMER-PAUSED", "Timer or stopwatch paused"),
    (Deed::TimerStopped, "TIMER-STOPPED", "Timer or stopwatch stopped"),
    (Deed::TimeUp, "TIME-UP", "Time was up"),
    (Deed::Shown, "TICKLET-SHOWN", "TickLet turned on"),
    (Deed::Hidden, "TICKLET-HIDDEN", "TickLet turned off"),
    (Deed::Moved, "TICKLET-MOVED", "TickLet moved"),
    (Deed::Alerted, "ALERT-SHOWN", "An alert appeared"),
    (Deed::BreakStarted, "BREAK-STARTED", "A break started"),
    (Deed::BreakEnded, "BREAK-ENDED", "A break ended"),
    (Deed::FocusStarted, "FOCUS-STARTED", "A target started"),
    (Deed::FocusEnded, "FOCUS-ENDED", "A target ended"),
    (Deed::ShortcutUsed, "SHORTCUT-USED", "A shortcut was used"),
    (Deed::TimerSet, "SET-TIMER", "Timer settings changed"),
    (Deed::LookSet, "SET-LOOK", "The look was changed"),
    (Deed::AlertsSet, "SET-ALERTS", "Alert settings changed"),
    (Deed::ShortcutsSet, "SET-SHORTCUTS", "Shortcuts changed"),
    (Deed::ClicksSet, "SET-CLICKS", "Click actions changed"),
    (Deed::PlaceSet, "SET-POSITION", "Position settings changed"),
    (Deed::UsageSet, "SET-USAGE", "Usage settings changed"),
    (Deed::HealthSet, "SET-HEALTH", "Health settings changed"),
    (Deed::FocusSet, "SET-FOCUS", "Target settings changed"),
    (Deed::UpdatesSet, "SET-UPDATES", "Update settings changed"),
    (Deed::Asleep, "ASLEEP", "The computer went to sleep"),
    (Deed::Awake, "AWAKE", "The computer woke up"),
    (Deed::Locked, "LOCKED", "Windows was locked"),
    (Deed::Unlocked, "UNLOCKED", "Windows was unlocked"),
    (Deed::BrowserConnected, "BROWSER-CONNECTED", "A browser connected"),
    (Deed::BrowserLost, "BROWSER-LOST", "A browser disconnected"),
    (Deed::UpdateLooked, "UPDATE-LOOKED", "Looked for an update"),
    (Deed::UpdateStarted, "UPDATE-STARTED", "An update was started"),
];

impl Deed {
    /// Holds no name and no choice of the user, so it is noted without the detailed log. PRIVACY.md lists these.
    pub fn is_plain(self) -> bool {
        matches!(self, Deed::BrowserConnected | Deed::BrowserLost | Deed::UpdateLooked | Deed::UpdateStarted)
    }

    fn facts(self) -> (&'static str, &'static str) {
        DEEDS.iter().find(|(d, ..)| *d == self).map_or(("", ""), |(_, code, words)| (code, words))
    }
}

impl What {
    pub fn is_problem(self) -> bool {
        matches!(self, What::Failed(..) | What::Crashed | What::NotClosed) || matches!(self, What::Checked(n) if n > 0)
    }

    /// For people.
    pub fn words(self) -> String {
        match self {
            What::Opened => "CountLet opened".into(),
            What::Closed => "CountLet closed".into(),
            What::NotClosed => "CountLet or Windows ended without closing".into(),
            What::Crashed => "CountLet crashed".into(),
            What::TrackingOn => "Usage tracking turned on".into(),
            What::TrackingOff => "Usage tracking turned off".into(),
            What::Failed(p, n) => format!("{}: {} (error {n})", p.of().name(), p.what()),
            What::Works(p) => format!("{} works again", p.of().name()),
            What::Started(c) => format!("{} started", c.name()),
            What::Off(c) => format!("{} turned off", c.name()),
            What::Checked(0) => "All components are working".into(),
            What::Checked(1) => "1 component needs attention".into(),
            What::Checked(n) => format!("{n} components need attention"),
            What::Did(d) => d.facts().1.into(),
        }
    }
}

const PLAIN: [(What, &str); 6] = [
    (What::Opened, "OPENED"),
    (What::Closed, "CLOSED"),
    (What::NotClosed, "NOT-CLOSED"),
    (What::Crashed, "CRASHED"),
    (What::TrackingOn, "TRACKING-ON"),
    (What::TrackingOff, "TRACKING-OFF"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Such as "2026-12-23 14:41:07".
    pub time: String,
    pub version: String,
    pub what: What,
}

impl fmt::Display for Entry {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}  {}  ", self.time, self.version)?;
        match self.what {
            What::Failed(p, number) => write!(f, "{}  failed  {number}", p.code()),
            What::Works(p) => write!(f, "{}  works again", p.code()),
            What::Started(c) => write!(f, "{}  started", c.code()),
            What::Off(c) => write!(f, "{}  off", c.code()),
            What::Checked(n) => write!(f, "CHECKED  problems  {n}"),
            What::Did(d) => f.write_str(d.facts().0),
            plain => f.write_str(PLAIN.iter().find(|(w, _)| *w == plain).map_or("", |(_, text)| text)),
        }
    }
}

impl Entry {
    /// Nothing if the line is not exactly one that CountLet writes.
    pub fn parse(line: &str) -> Option<Entry> {
        let time = line.get(..19)?;
        let shape = |(i, c): (usize, char)| match i {
            4 | 7 => c == '-',
            10 => c == ' ',
            13 | 16 => c == ':',
            _ => c.is_ascii_digit(),
        };
        let mut parts = line[19..].strip_prefix("  ")?.split("  ");
        let version = parts.next()?;
        let is_version = version.len() <= 12 && version.chars().all(|c| c.is_ascii_digit() || c == '.');
        let code = parts.next()?;
        let what = match (parts.next(), parts.next()) {
            (None, None) => match DEEDS.iter().find(|(_, c, _)| *c == code) {
                Some((d, ..)) => What::Did(*d),
                None => PLAIN.iter().find(|(_, text)| *text == code)?.0,
            },
            (Some("started"), None) => What::Started(Component::from_code(code)?),
            (Some("off"), None) => What::Off(Component::from_code(code)?),
            (Some("problems"), Some(n)) if code == "CHECKED" => What::Checked(n.parse().ok()?),
            (Some("works again"), None) => What::Works(Problem::from_code(code)?),
            (Some("failed"), Some(n)) => What::Failed(Problem::from_code(code)?, n.parse().ok()?),
            _ => return None,
        };
        let ok = time.chars().enumerate().all(shape) && is_version && parts.next().is_none();
        ok.then(|| Entry { time: time.into(), version: version.into(), what })
    }
}

/// The log without lines before `first_day`, such as "2026-12-09", and without anything foreign.
/// Nothing if it can stay as it is.
pub fn tidied(log: &str, first_day: &str) -> Option<String> {
    let entries: Vec<_> = log.lines().map(Entry::parse).collect();
    let mut keep: Vec<_> = entries.iter().flatten().filter(|e| e.time.as_str() >= first_day).collect();
    if log.len() > LONGEST {
        keep.drain(..keep.len() / 2);
    }
    (keep.len() < entries.len()).then(|| keep.iter().map(|e| format!("{e}\r\n")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(what: What) -> Entry {
        Entry { time: "2026-12-23 14:41:07".into(), version: "0.1.0".into(), what }
    }

    #[test]
    fn lines_can_be_read_again() {
        let all = PLAIN.iter().map(|(w, _)| *w);
        let failed = Problem::ALL.iter().flat_map(|p| [What::Failed(*p, -5), What::Works(*p)]);
        let parts = Component::ALL.iter().flat_map(|c| [What::Started(*c), What::Off(*c)]);
        let deeds = DEEDS.iter().map(|(d, ..)| What::Did(*d));
        for what in all.chain(failed).chain(parts).chain(deeds).chain([What::Checked(0), What::Checked(12)]) {
            assert!(!what.words().is_empty());
            let e = entry(what);
            assert_eq!(Entry::parse(&e.to_string()), Some(e));
        }
        assert_eq!(entry(What::Failed(Problem::UsageSave, 10)).to_string(), "2026-12-23 14:41:07  0.1.0  USAGE-SAVE  failed  10");
    }

    #[test]
    fn foreign_lines_are_refused() {
        for bad in [
            "",
            "hello",
            "2026-12-23 14:41:07",
            "2026-12-23 14:41:07  0.1.0  SECRET",
            "2026-12-23 14:41:07  0.1.0  SECRET  started",
            "2026-12-23 14:41:07  0.1.0  SECRET  problems  1",
            "2026-12-23 14:41:07  Someone  OPENED",
            "2026-12-23 14:41:07  0.1.0  USAGE-SAVE  failed  shop.example",
            "2026-12-23 14:41:07  0.1.0  USAGE-SAVE  failed  10  more",
            "2026-12-2x 14:41:07  0.1.0  OPENED",
            "äääääääääääääääääääääää",
        ] {
            assert_eq!(Entry::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn old_and_foreign_lines_go() {
        let line = |day: &str| Entry { time: format!("{day} 08:00:00"), ..entry(What::Opened) }.to_string() + "\r\n";
        let good = line("2026-12-09") + &line("2026-12-20");
        assert_eq!(tidied(&good, "2026-12-09"), None);
        assert_eq!(tidied(&format!("{}secret\r\n{good}", line("2026-12-08")), "2026-12-09"), Some(good));
        assert_eq!(tidied("", "2026-12-09"), None);
        let long = line("2026-12-20").repeat(LONGEST / 30);
        assert!(tidied(&long, "2026-12-09").unwrap().len() < long.len() * 6 / 10);
    }
}
