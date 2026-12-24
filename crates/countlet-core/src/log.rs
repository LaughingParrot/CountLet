//! The lines of the diagnostic log. They hold only a time, a version, codes from a fixed list and a number,
//! so nothing about the user, their apps or their websites can get into the log, nor out of it again.

use crate::health::Problem;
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
            (None, None) => PLAIN.iter().find(|(_, text)| *text == code)?.0,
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
        for what in all.chain(failed) {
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
