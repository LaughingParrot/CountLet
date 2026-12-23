//! Notices what fails: keeps the diagnostic log, the state of every component, and a note about a crash.
//! Without `start`, as in most tests, nothing is written.

use crate::{
    hub_news,
    win::{clock, crash},
};
use countlet_core::{
    feedback::Crash,
    health::{Health, Problem},
    log::{tidied, Entry, What, DAYS},
    private::{clean, Known},
};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const LOG: &str = "countlet.log";
/// Written while Countlet breaks down.
pub const CRASH: &str = "crash.txt";
/// There as long as Countlet is open.
const OPEN: &str = "open.txt";
/// A failure that repeats is written each time at first, and then only now and then.
const ALWAYS: u32 = 5;
const SOMETIMES: u32 = 60;

struct Diag {
    folder: PathBuf,
    health: Health,
    since: String,
    /// Not yet shown to the user.
    untold: Vec<Problem>,
}

static STATE: Mutex<Option<Diag>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut Diag) -> T) -> Option<T> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner).as_mut().map(f)
}

fn time_text(ms: i64) -> String {
    let t = clock::local(ms).unwrap_or_default();
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

impl Diag {
    fn new(folder: &Path) -> Diag {
        Diag { folder: folder.into(), health: Health::default(), since: time_text(clock::utc()), untold: Vec::new() }
    }

    fn write(&self, what: What) {
        let e = Entry { time: time_text(clock::utc()), version: VERSION.into(), what };
        let _ = fs::create_dir_all(&self.folder);
        // One piece, because other processes of Countlet write here too.
        let file = fs::OpenOptions::new().create(true).append(true).open(self.folder.join(LOG));
        let _ = file.and_then(|mut f| f.write_all(format!("{e}\r\n").as_bytes()));
    }

    fn entries(&self) -> Vec<Entry> {
        let text = fs::read(self.folder.join(LOG)).unwrap_or_default();
        String::from_utf8_lossy(&text).lines().filter_map(Entry::parse).collect()
    }

    fn tidy(&self) -> io::Result<()> {
        let path = self.folder.join(LOG);
        let text = fs::read(&path)?;
        let first = time_text(clock::utc() - i64::from(DAYS) * 86_400_000);
        if let Some(short) = tidied(&String::from_utf8_lossy(&text), &first[..10]) {
            let new = path.with_extension("new");
            fs::write(&new, short)?;
            fs::rename(new, path)?;
        }
        Ok(())
    }

    /// What is known about the last time, if Countlet crashed then. `booted` is when Windows was started.
    fn last_end(&self, booted: i64) -> Option<Crash> {
        let read = |name| fs::read(self.folder.join(name)).ok().map(|b| String::from_utf8_lossy(&b).into_owned());
        let open = read(OPEN);
        if let Some(c) = read(CRASH).and_then(|t| Crash::parse(&t)) {
            self.write(What::Crashed);
            // From now on the file holds no private details. The report still says what was replaced.
            let clean = Crash { why: clean(&c.why, &known()).0, ..c.clone() };
            let _ = fs::write(self.folder.join(CRASH), clean.text());
            return Some(c);
        }
        let last = Crash::parse(&open?);
        self.write(What::NotClosed);
        // The computer lost power, or was reset. That says nothing about Countlet.
        last.filter(|c| c.at > booted)
    }

    fn open(&self) {
        let _ = fs::create_dir_all(&self.folder);
        let _ = fs::write(self.folder.join(OPEN), Crash::unknown(VERSION, clock::utc()).text());
        self.write(What::Opened);
    }

    fn failed(&mut self, p: Problem, number: i64) -> bool {
        let tell = self.health.failed(p, number, &time_text(clock::utc()));
        let times = self.health.seen(p).map_or(0, |s| s.times);
        if times <= ALWAYS || times.is_multiple_of(SOMETIMES) {
            self.write(What::Failed(p, number));
        }
        if tell {
            self.untold.push(p);
        }
        tell
    }

    /// What other processes of Countlet, for AI apps and browsers, have written.
    fn hear_others(&mut self) {
        let entries = self.entries();
        for p in [Problem::AiRead, Problem::LinkRelay] {
            let about = |w: What| matches!(w, What::Failed(q, _) | What::Works(q) if q == p);
            match entries.iter().rfind(|e| e.time >= self.since && about(e.what)).map(|e| (&e.time, e.what)) {
                Some((time, What::Failed(_, n))) if self.health.seen(p).is_none_or(|s| !s.ongoing) => {
                    self.health.failed(p, n, time);
                }
                Some((_, What::Works(_))) => {
                    self.health.works(p);
                }
                _ => {}
            }
        }
    }
}

/// For the main program. Gives the crash of the last time, if there was one.
pub fn start(folder: &Path) -> Option<Crash> {
    let d = Diag::new(folder);
    let _ = d.tidy();
    let booted = clock::utc() - clock::now().as_millis() as i64;
    let last = d.last_end(booted);
    d.open();
    crash::watch(&folder.join(CRASH));
    *STATE.lock().unwrap_or_else(PoisonError::into_inner) = Some(d);
    last
}

/// For the processes that talk to a browser or an AI app.
pub fn start_beside(folder: &Path) {
    crash::watch(&folder.join(CRASH));
    *STATE.lock().unwrap_or_else(PoisonError::into_inner) = Some(Diag::new(folder));
}

/// Countlet closes as it should.
pub fn end() {
    with(|d| {
        d.write(What::Closed);
        was_ended(&d.folder);
    });
}

/// The installer has ended a copy that did not answer.
pub fn was_ended(folder: &Path) {
    let _ = fs::remove_file(folder.join(OPEN));
}

/// The user has decided about the report.
pub fn forget_crash() {
    with(|d| fs::remove_file(d.folder.join(CRASH)));
}

/// Can be called from any thread.
pub fn failed(p: Problem, number: impl Into<i64>) {
    if with(|d| d.failed(p, number.into())) == Some(true) {
        hub_news();
    }
}

pub fn works(p: Problem) {
    with(|d| {
        if d.health.works(p) {
            d.write(What::Works(p));
        }
    });
}

/// For a result that is not needed further.
pub fn check<T>(p: Problem, r: io::Result<T>) -> Option<T> {
    match r {
        Ok(t) => {
            works(p);
            Some(t)
        }
        Err(e) => {
            failed(p, e.raw_os_error().unwrap_or(-1));
            None
        }
    }
}

pub fn note(what: What) {
    with(|d| d.write(what));
}

/// What the user was not told yet.
pub fn take_untold() -> Vec<Problem> {
    with(|d| std::mem::take(&mut d.untold)).unwrap_or_default()
}

pub fn health() -> Health {
    with(|d| {
        d.hear_others();
        d.health.clone()
    })
    .unwrap_or_default()
}

pub fn entries() -> Vec<Entry> {
    with(|d| d.entries()).unwrap_or_default()
}

pub fn folder() -> Option<PathBuf> {
    with(|d| d.folder.clone())
}

pub fn clear() -> bool {
    let gone = |r: io::Result<()>| r.is_ok() || r.is_err_and(|e| e.kind() == io::ErrorKind::NotFound);
    with(|d| gone(fs::remove_file(d.folder.join(LOG)))).unwrap_or(false)
}

/// What must not get into a report.
pub fn known() -> Known {
    let text = |name| std::env::var_os(name).map(|v| v.to_string_lossy().into_owned()).unwrap_or_default();
    let home = PathBuf::from(text("USERPROFILE"));
    let folder = home.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut users = vec![text("USERNAME"), folder];
    users.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    // The longer one first, so that nothing is left of it.
    users.sort_by_key(|u| std::cmp::Reverse(u.len()));
    Known { users, computer: text("COMPUTERNAME") }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("countlet-diag-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn whats(d: &Diag) -> Vec<What> {
        d.entries().into_iter().map(|e| e.what).collect()
    }

    #[test]
    fn a_normal_end_leaves_no_question() {
        let dir = folder("normal");
        let d = Diag::new(&dir);
        assert_eq!(d.last_end(0), None);
        d.open();
        was_ended(&dir);
        assert_eq!(d.last_end(0), None);
        assert_eq!(whats(&d), [What::Opened]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_end_without_closing_is_noticed_unless_the_power_went() {
        let dir = folder("unclosed");
        let d = Diag::new(&dir);
        d.open();
        assert_eq!(d.last_end(i64::MAX), None, "Windows was started after that");
        assert_eq!(d.last_end(0).map(|c| c.version), Some(VERSION.to_owned()));
        assert_eq!(whats(&d), [What::Opened, What::NotClosed, What::NotClosed]);
        fs::write(dir.join(OPEN), b"\xFFnonsense").unwrap();
        assert_eq!(d.last_end(0), None);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_crash_is_found_at_the_next_start() {
        let dir = folder("crash");
        let d = Diag::new(&dir);
        d.open();
        let c = Crash { version: "0.1.0".into(), at: 5, why: "a.rs:1:2: oops".into() };
        fs::write(dir.join(CRASH), c.text()).unwrap();
        assert_eq!(d.last_end(i64::MAX), Some(c.clone()));
        assert_eq!(whats(&d).last(), Some(&What::Crashed));
        // The note on the disk loses private details, and is still the same crash.
        let c = Crash { why: r"a.rs:1:2: no C:\Users\maria\x".into(), ..c };
        fs::write(dir.join(CRASH), c.text()).unwrap();
        assert_eq!(d.last_end(i64::MAX).as_ref(), Some(&c));
        let kept = Crash::parse(&fs::read_to_string(dir.join(CRASH)).unwrap()).unwrap();
        assert_eq!((kept.why.as_str(), kept.mark()), ("a.rs:1:2: no [folder removed]", c.mark()));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_failure_that_repeats_does_not_fill_the_log() {
        let dir = folder("repeat");
        let mut d = Diag::new(&dir);
        let told = (0..130).filter(|_| d.failed(Problem::UsageSave, 10)).count();
        assert_eq!((told, d.untold.len()), (1, 1));
        assert_eq!(whats(&d).len(), 5 + 2);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn old_lines_and_foreign_ones_go_at_the_start() {
        let dir = folder("tidy");
        let d = Diag::new(&dir);
        d.open();
        let path = dir.join(LOG);
        let new = fs::read_to_string(&path).unwrap();
        fs::write(&path, format!("2020-01-01 00:00:00  0.1.0  OPENED\r\nsecret\r\n{new}")).unwrap();
        d.tidy().unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), new);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn failures_in_other_processes_are_heard() {
        let dir = folder("others");
        let mut d = Diag::new(&dir);
        let mut other = Diag::new(&dir);
        other.failed(Problem::AiRead, 14);
        d.hear_others();
        d.hear_others();
        let s = d.health.seen(Problem::AiRead).unwrap();
        assert_eq!((s.times, s.number, s.ongoing), (1, 14, true));
        other.write(What::Works(Problem::AiRead));
        d.hear_others();
        assert!(!d.health.seen(Problem::AiRead).unwrap().ongoing);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn this_computer_is_known() {
        let k = known();
        assert!(!k.computer.is_empty() && k.users.iter().all(|u| !u.is_empty()) && !k.users.is_empty());
    }
}
