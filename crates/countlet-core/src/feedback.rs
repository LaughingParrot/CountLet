//! Reports and ideas for the developer. CountLet sends nothing by itself: it opens a ready-made issue on the
//! project site, which the user submits there, or gives the text to copy.

use crate::{
    health::{Health, Problem},
    log::{Entry, What},
    private::{clean, Known, Removed},
};

/// Where new issues are made. Without an address, reports can only be copied.
pub const SITE: Option<&str> = Some("https://github.com/LaughingParrot/CountLet/issues/new");
/// Where the project lives, and where it can get a star.
pub const PROJECT: &str = "https://github.com/LaughingParrot/CountLet";
/// How anybody can take part.
pub const GUIDE: &str = "https://github.com/LaughingParrot/CountLet/blob/main/CONTRIBUTING.md";
/// Browsers and sites refuse much longer addresses.
const LONGEST_ADDRESS: usize = 7000;
const MOST_LINES: usize = 30;
const LONGEST_REASON: usize = 1500;

/// What the user wants to tell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Subject {
    /// Perhaps about something that CountLet has noticed.
    Problem(Option<Problem>),
    Crash(Crash),
    Idea,
    /// CountLet is being uninstalled, perhaps with a reason.
    Leaving(String),
}

/// How CountLet ended the last time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Crash {
    pub version: String,
    /// UTC in milliseconds.
    pub at: i64,
    /// Where and why, in the words of the program.
    pub why: String,
}

impl Crash {
    pub fn unknown(version: &str, at: i64) -> Crash {
        Crash { version: version.into(), at, why: "ended without closing, for an unknown reason".into() }
    }

    /// As it is written while CountLet breaks down.
    pub fn text(&self) -> String {
        format!("{}\n{}\n{}", self.version, self.at, self.why)
    }

    pub fn parse(text: &str) -> Option<Crash> {
        let mut parts = text.splitn(3, '\n');
        let version = parts.next()?.trim();
        let at = parts.next()?.trim().parse().ok()?;
        let why: String = parts.next()?.trim().chars().take(LONGEST_REASON).collect();
        let fine = !version.is_empty() && version.len() <= 12 && version.chars().all(|c| c.is_ascii_digit() || c == '.');
        (fine && !why.is_empty()).then(|| Crash { version: version.into(), at, why })
    }

    /// The same for the same fault. It holds nothing private.
    pub fn mark(&self) -> String {
        // The place comes first and does not change; the rest can hold changing numbers.
        let place = self.why.split(": ").next().unwrap_or_default();
        let hash = place.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
        format!("{} {hash:016x}", self.version)
    }
}

/// The same crash is asked about once a day. `last` is the last one, and when it was asked about.
pub fn asks_about(crash: &Crash, last: Option<&(String, i64)>, now: i64) -> bool {
    const DAY: i64 = 86_400_000;
    last.is_none_or(|(mark, at)| *mark != crash.mark() || !(0..DAY).contains(&(now - at)))
}

/// About this copy of CountLet and this computer.
#[derive(Debug, Clone)]
pub struct Here<'a> {
    pub version: &'a str,
    /// Such as "11, build 26300".
    pub windows: &'a str,
    pub known: &'a Known,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub text: String,
    pub removed: Removed,
}

impl Subject {
    fn title(&self) -> String {
        match self {
            Subject::Problem(None) => "Problem: ".into(),
            Subject::Problem(Some(p)) => format!("{}: {}", p.of().name(), p.what()),
            Subject::Crash(c) => format!("Crash in version {}", c.version),
            Subject::Idea => "Idea: ".into(),
            Subject::Leaving(why) if why.is_empty() => "Uninstalled".into(),
            Subject::Leaving(why) => format!("Uninstalled: {why}"),
        }
    }

    /// The technical part, if this subject has one.
    pub fn report(&self, here: &Here, health: &Health, log: &[Entry]) -> Report {
        let mut rows: Vec<(&str, String)> = Vec::new();
        let mut removed = Removed::default();
        match self {
            Subject::Idea | Subject::Leaving(_) => return Report::default(),
            Subject::Problem(None) => {}
            Subject::Problem(Some(p)) => {
                rows.push(("Component", p.of().name().into()));
                rows.push(("Problem", format!("{}: {}", p.code(), p.what())));
                if let Some(s) = health.seen(*p) {
                    let times = if s.times == 1 { "Once".into() } else { format!("{} times", s.times) };
                    rows.push(("Seen", format!("{times} since {}, error {}", s.since, s.number)));
                }
            }
            Subject::Crash(c) => {
                let (why, n) = clean(&c.why, here.known);
                removed = n;
                rows.push(("Crash", why));
                if c.version != here.version {
                    rows.push(("In version", c.version.clone()));
                }
            }
        }
        rows.push(("CountLet", here.version.into()));
        rows.push(("Windows", here.windows.into()));
        let mut text: String = rows.iter().map(|(name, value)| format!("{name:<11}{value}\n")).collect();
        let last = &log[log.len().saturating_sub(MOST_LINES)..];
        if !last.is_empty() {
            text.push('\n');
            text.extend(last.iter().map(|e| line(e) + "\n"));
        }
        Report { text: text.trim_end().into(), removed }
    }
}

fn line(e: &Entry) -> String {
    match e.what {
        What::Failed(p, n) => format!("{}  {}  {}, error {n}", e.time, p.code(), p.what()),
        _ => e.to_string(),
    }
}

/// What the user shares in the end: their own words and the report, both without private details.
pub fn whole(typed: &str, report: &str, known: &Known) -> Report {
    let (typed, a) = clean(typed.trim(), known);
    let (report, b) = clean(report.trim(), known);
    let text = match (typed.is_empty(), report.is_empty()) {
        (_, true) => typed,
        (true, _) => report,
        _ => format!("{typed}\n\n{report}"),
    };
    Report { text, removed: a + b }
}

/// The address of a new issue with everything filled in. The oldest lines go if it would be too long.
pub fn address(site: &str, subject: &Subject, typed: &str, report: &str) -> Option<String> {
    let safe = site.starts_with("https://") && site.chars().all(|c| c.is_ascii_graphic() && !"?#\"'<>^`".contains(c));
    if !safe {
        return None;
    }
    let title = encoded(&subject.title());
    let start = format!("{site}?title={title}&body=");
    // Signs in the text must not end the frame around it.
    let report = report.trim().replace("```", "'''");
    let (facts, log) = report.split_once("\n\n").unwrap_or((&report, ""));
    let mut left = LONGEST_ADDRESS.saturating_sub(start.len() + encoded("\n\n```\n\n\n\n```").len());
    // The user's own words come first, then the facts, then as many of the last lines as fit.
    let mut fitting = |text: &str, most: usize| {
        let mut room = left.min(most);
        let fits = |c: &char| {
            let len = encoded(c.encode_utf8(&mut [0; 4])).len();
            let ok = len <= room;
            room -= if ok { len } else { room };
            ok
        };
        let part: String = text.chars().take_while(fits).collect();
        left -= encoded(&part).len();
        part
    };
    let typed = fitting(typed.trim(), LONGEST_ADDRESS / 2);
    let mut report = fitting(facts, LONGEST_ADDRESS);
    let mut lines = Vec::new();
    for l in log.lines().rev() {
        let size = encoded(l).len() + 3;
        if size > left {
            break;
        }
        left -= size;
        lines.push(l);
    }
    if !lines.is_empty() {
        lines.reverse();
        report = format!("{report}\n\n{}", lines.join("\n"));
    }
    let body = if report.is_empty() { typed } else { format!("{typed}\n\n```\n{report}\n```") };
    Some(start + &encoded(body.trim()))
}

fn encoded(text: &str) -> String {
    let one = |b: u8| match b {
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => char::from(b).to_string(),
        _ => format!("%{b:02X}"),
    };
    text.bytes().map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known() -> Known {
        Known { users: vec!["Maria".into()], computer: "DESK-77".into() }
    }

    fn entry(second: usize, what: What) -> Entry {
        Entry { time: format!("2026-12-23 14:41:{second:02}"), version: "0.1.0".into(), what }
    }

    #[test]
    fn a_report_about_a_component() {
        let known = known();
        let here = Here { version: "0.1.0", windows: "11, build 26300", known: &known };
        let mut health = Health::default();
        health.failed(Problem::UsageSave, 10, "14:41");
        health.failed(Problem::UsageSave, 10, "14:42");
        let log = [entry(1, What::Opened), entry(2, What::Failed(Problem::UsageSave, 10))];
        let r = Subject::Problem(Some(Problem::UsageSave)).report(&here, &health, &log);
        assert_eq!(
            r.text,
            "Component  Usage tracking\n\
             Problem    USAGE-SAVE: the data could not be written\n\
             Seen       2 times since 14:41, error 10\n\
             CountLet   0.1.0\n\
             Windows    11, build 26300\n\n\
             2026-12-23 14:41:01  0.1.0  OPENED\n\
             2026-12-23 14:41:02  USAGE-SAVE  the data could not be written, error 10"
        );
        assert!(r.removed.is_empty());
        assert_eq!(whole("", &r.text, &known), r, "a report of CountLet has nothing to remove");
        let many: Vec<_> = (0..60).map(|i| entry(i, What::Opened)).collect();
        assert_eq!(Subject::Problem(None).report(&here, &health, &many).text.lines().count(), 2 + 1 + MOST_LINES);
        assert_eq!(Subject::Idea.report(&here, &health, &log), Report::default());
    }

    #[test]
    fn a_crash_is_read_again_and_cleaned() {
        let c = Crash { version: "0.1.0".into(), at: 5, why: "src/app.rs:1:2: no C:\\Users\\Maria\\x\nmore".into() };
        assert_eq!(Crash::parse(&c.text()), Some(c.clone()));
        let known = known();
        let here = Here { version: "0.2.0", windows: "11", known: &known };
        let r = Subject::Crash(c).report(&here, &Health::default(), &[]);
        assert!(r.text.starts_with("Crash      src/app.rs:1:2: no [folder removed]\nmore\nIn version 0.1.0"), "{}", r.text);
        assert_eq!(r.removed.text(), "1 folder path");
        for bad in ["", "0.1.0", "0.1.0\nx\ny", "0.1.0\n5\n", "Maria\n5\ny", "\0\0\0"] {
            assert_eq!(Crash::parse(bad), None, "{bad}");
        }
        assert_eq!(Crash::parse(&format!("0.1.0\n5\n{}", "é".repeat(5000))).unwrap().why.chars().count(), LONGEST_REASON);
    }

    #[test]
    fn the_same_crash_is_asked_about_once_a_day() {
        let crash = |why: &str| Crash { version: "0.1.0".into(), at: 0, why: why.into() };
        let c = crash("app.rs:1:2: index is 5");
        assert!(asks_about(&c, None, 1000));
        let last = (c.mark(), 1000);
        assert!(!asks_about(&crash("app.rs:1:2: index is 6"), Some(&last), 2000));
        assert!(asks_about(&crash("app.rs:9:2: index is 5"), Some(&last), 2000));
        assert!(asks_about(&c, Some(&last), 1000 + 86_400_000));
        assert!(asks_about(&c, Some(&last), 0), "the clock was changed");
        assert!(!c.mark().contains("app"));
    }

    #[test]
    fn what_is_shared_is_always_clean() {
        let r = whole(" I am Maria ", "on DESK-77", &known());
        assert_eq!((r.text.as_str(), r.removed.names), ("I am [name removed]\n\non [name removed]", 2));
        assert_eq!(whole(" x ", " ", &known()).text, "x");
    }

    #[test]
    fn the_address_of_an_issue() {
        let site = "https://site.example/o/countlet/issues/new";
        let a = address(site, &Subject::Idea, "Größer & mehr", "").unwrap();
        assert_eq!(a, format!("{site}?title=Idea%3A%20&body=Gr%C3%B6%C3%9Fer%20%26%20mehr"));
        let report = format!("CountLet 1\n\nfirst{}\n{}", "x".repeat(3000), "last");
        let long = address(site, &Subject::Problem(None), &"y".repeat(3500), &format!("{report}{}", "z".repeat(1000))).unwrap();
        assert!(long.len() <= LONGEST_ADDRESS && long.contains("CountLet%201") && !long.contains("first") && long.contains("last"));
        let huge_start = std::time::Instant::now();
        let huge = address(site, &Subject::Problem(None), &"é".repeat(50_000), &"é\n".repeat(20_000)).unwrap();
        assert!(huge.len() <= LONGEST_ADDRESS && huge_start.elapsed().as_secs() < 2);
        assert!(address(site, &Subject::Problem(None), "", "a```b").unwrap().contains("a%27%27%27b"));
        for bad in ["http://site.example", "file:///c:/x", "https://a b", "https://a?x=1", ""] {
            assert_eq!(address(bad, &Subject::Idea, "", ""), None);
        }
        assert!(SITE.is_none_or(|s| address(s, &Subject::Idea, "", "").is_some()));
    }
}
