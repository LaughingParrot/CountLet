//! The decisions of usage tracking. News comes in as values, so nothing here needs real windows.

use super::store::{Fault, RunInfo};
use countlet_core::{
    files::{file_in_title, reads_titles_of},
    settings::UsageSettings,
    usage::{Detail, Ended, Front, Period, Stamp, Tracker},
};
use std::collections::{BTreeMap, BTreeSet};

const MINUTE: i64 = 60_000;
/// Kept in memory while the database cannot be written.
const MOST_ROWS: usize = 10_000;
/// Smaller differences between the clocks are only rounding.
const SLEPT: i64 = 2000;
/// The time of the last input is worked out from two clocks that do not tick together.
const JITTER: i64 = 100;

/// What a window shows about its program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    pub pid: u32,
    pub exe: String,
    pub opened: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Now {
    pub at: Stamp,
    /// Milliseconds since Windows started, without the time asleep.
    pub awake: i64,
}

/// What to do about the user perhaps being away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    /// Look again after this many milliseconds.
    LookIn(i64),
    /// Find out whether the app in front plays sound, then call `heard`.
    Listen,
    Away,
}

struct Current {
    exe: String,
    /// Nothing for an excepted app.
    run: Option<u64>,
}

pub struct Watcher {
    settings: UsageSettings,
    tracker: Tracker,
    current: Option<Current>,
    /// Programs that are still open, by process, file and start.
    open: Vec<(App, u64)>,
    runs: BTreeMap<u64, RunInfo>,
    next_run: u64,
    locked: bool,
    /// The last sign of the user, while they are away.
    away: Option<i64>,
    /// When sound was last heard.
    heard: i64,
    last: Option<Now>,
    // Not written yet.
    untold: BTreeSet<u64>,
    periods: BTreeMap<u64, Period>,
    details: BTreeMap<u64, Detail>,
}

impl Watcher {
    pub fn new(settings: UsageSettings) -> Watcher {
        Watcher {
            settings,
            tracker: Tracker::new(),
            current: None,
            open: Vec::new(),
            runs: BTreeMap::new(),
            next_run: 0,
            locked: false,
            away: None,
            heard: i64::MIN / 2,
            last: None,
            untold: BTreeSet::new(),
            periods: BTreeMap::new(),
            details: BTreeMap::new(),
        }
    }

    pub fn settings(&self) -> &UsageSettings {
        &self.settings
    }

    pub fn is_away(&self) -> bool {
        self.away.is_some()
    }

    /// The program in front, if one is being recorded or left out.
    pub fn exe(&self) -> Option<&str> {
        self.current.as_ref().map(|c| c.exe.as_str())
    }

    /// `app` is in front now. Gives a number for a program seen for the first time,
    /// so that the caller can report its end.
    pub fn front(&mut self, app: &App, name: impl FnOnce() -> String, old_gone: bool, at: Stamp) -> Option<u64> {
        if self.locked || self.is_away() {
            return None;
        }
        let mut new = None;
        let run = if self.settings.is_excepted(&app.exe) {
            None
        } else if let Some((_, id)) = self.open.iter().find(|(a, _)| a == app) {
            Some(*id)
        } else {
            self.next_run += 1;
            let id = self.next_run;
            let opened = app.opened.unwrap_or(at.wall);
            self.runs.insert(id, RunInfo { id, exe: app.exe.clone(), name: name(), opened, closed: None });
            self.open.push((app.clone(), id));
            self.untold.insert(id);
            new = Some(id);
            new
        };
        self.current = Some(Current { exe: app.exe.clone(), run });
        self.tracker.front(Front { run }, old_gone, at);
        new
    }

    /// The taskbar, the Start menu or nothing at all is in front. That does not interrupt,
    /// unless it is there because the last window closed.
    pub fn covered(&mut self, old_gone: bool, at: Stamp) {
        if old_gone {
            self.finish(Ended::Closed, at);
        }
    }

    pub fn program_ended(&mut self, run: u64, at: Stamp) {
        self.open.retain(|(_, id)| *id != run);
        if let Some(r) = self.runs.get_mut(&run) {
            r.closed = Some(at.wall);
            self.untold.insert(run);
        }
        if self.current.as_ref().is_some_and(|c| c.run == Some(run)) {
            self.finish(Ended::Closed, at);
        }
    }

    pub fn finish(&mut self, why: Ended, at: Stamp) {
        self.tracker.stop(why, at);
        self.current = None;
    }

    /// Whether the title of the window in front may be read at all.
    pub fn wants_title(&self) -> bool {
        self.settings.files
            && self.current.as_ref().is_some_and(|c| c.run.is_some() && reads_titles_of(&c.exe))
    }

    pub fn shown(&mut self, title: &str, page: Option<u32>, at: Stamp) {
        if let Some(c) = self.current.as_ref().filter(|_| self.wants_title()) {
            self.tracker.detail(file_in_title(&c.exe, title).map(|file| (file, page)), at);
        }
    }

    pub fn change(&mut self, settings: UsageSettings, at: Stamp) {
        if !settings.files {
            self.tracker.detail(None, at);
        }
        if let Some(c) = self.current.as_mut().filter(|c| settings.is_excepted(&c.exe)) {
            c.run = None;
            self.tracker.front(Front { run: None }, false, at);
        }
        self.settings = settings;
    }

    pub fn locked(&mut self, yes: bool, at: Stamp) {
        self.locked = yes;
        if yes {
            self.finish(Ended::Locked, at);
        } else {
            self.away = None;
        }
    }

    /// True after a sleep that Windows did not announce. The time asleep is left out.
    pub fn slept(&mut self, now: Now) -> bool {
        let Some(last) = self.last.replace(now) else { return false };
        let awake = (now.awake - last.awake).max(0);
        if now.at.up - last.at.up - awake <= SLEPT {
            return false;
        }
        self.finish(Ended::Sleep, Stamp { wall: last.at.wall + awake, up: last.at.up + awake });
        true
    }

    fn limit(&self) -> i64 {
        i64::from(self.settings.away_mins) * MINUTE
    }

    /// `input` is when the mouse or keyboard was last used, on the clock that only goes forward.
    pub fn presence(&self, input: i64, at: Stamp) -> Presence {
        if self.locked || self.is_away() || self.current.is_none() {
            return Presence::LookIn(MINUTE);
        }
        match self.limit() - (at.up - input) {
            left if left > 0 => Presence::LookIn(left),
            _ => Presence::Listen,
        }
    }

    /// The answer to `Listen`.
    pub fn heard(&mut self, sound: bool, input: i64, at: Stamp) -> Presence {
        if sound {
            self.heard = at.up;
        }
        match self.presence(input, at) {
            Presence::Listen => {}
            other => return other,
        }
        let present = input.max(self.heard);
        let left = self.limit() - (at.up - present);
        if left > 0 {
            // Sound may stop at any time, so look often.
            return Presence::LookIn(left.min(MINUTE));
        }
        self.finish(Ended::Away, Stamp { wall: at.wall - (at.up - present), up: present });
        self.away = Some(present);
        Presence::Away
    }

    /// The user was away and is back.
    pub fn returned(&mut self, input: i64) -> bool {
        let back = self.away.is_some_and(|since| input > since + JITTER);
        if back {
            self.away = None;
        }
        back
    }

    /// Something still has to be written, now or later.
    pub fn has_news(&self) -> bool {
        self.tracker.is_busy() || !(self.untold.is_empty() && self.periods.is_empty() && self.details.is_empty())
    }

    /// `input` is the last sign of the user, or `i64::MAX` if nothing can be dated back any more.
    /// Hands over everything new. What could not be written is kept for the next time.
    pub fn flush(
        &mut self,
        at: Stamp,
        input: i64,
        write: impl FnOnce(&[RunInfo], &[Period], &[Detail]) -> Result<(), Fault>,
    ) -> Result<(), Fault> {
        let (periods, details) = self.tracker.take(at, input.max(self.heard));
        self.periods.extend(periods.into_iter().map(|p| (p.key, p)));
        self.details.extend(details.into_iter().map(|d| (d.key, d)));
        while self.periods.len() > MOST_ROWS {
            self.periods.pop_first();
        }
        while self.details.len() > MOST_ROWS {
            self.details.pop_first();
        }
        let runs: Vec<_> = self.untold.iter().filter_map(|id| self.runs.get(id).cloned()).collect();
        let periods: Vec<_> = self.periods.values().cloned().collect();
        let details: Vec<_> = self.details.values().cloned().collect();
        write(&runs, &periods, &details)?;
        self.forget_told();
        Ok(())
    }

    fn forget_told(&mut self) {
        self.untold.clear();
        self.periods.clear();
        self.details.clear();
        self.runs.retain(|_, r| r.closed.is_none());
    }

    /// Before data is deleted: the open period must not bring the deleted time back.
    pub fn forget_unwritten(&mut self, at: Stamp) {
        self.finish(Ended::Switched, at);
        self.tracker.take(at, i64::MAX);
        self.forget_told();
        self.tell_all_runs();
    }

    /// For a new database.
    pub fn tell_all_runs(&mut self) {
        self.untold.extend(self.runs.keys());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use countlet_core::usage::Ended::*;

    fn at(ms: i64) -> Stamp {
        Stamp { wall: ms, up: ms }
    }

    fn app(pid: u32, exe: &str) -> App {
        App { pid, exe: exe.into(), opened: Some(1) }
    }

    fn watcher(change: impl FnOnce(&mut UsageSettings)) -> Watcher {
        let mut s = UsageSettings { on: true, ..Default::default() };
        change(&mut s);
        Watcher::new(s)
    }

    fn show(w: &mut Watcher, a: &App, ms: i64) -> Option<u64> {
        w.front(a, || a.exe.to_uppercase(), false, at(ms))
    }

    type Written = (Vec<RunInfo>, Vec<Period>, Vec<Detail>);

    fn written(w: &mut Watcher, ms: i64) -> Written {
        let mut all = Written::default();
        w.flush(at(ms), i64::MAX, |r, p, d| {
            all = (r.to_vec(), p.to_vec(), d.to_vec());
            Ok(())
        })
        .unwrap();
        all
    }

    fn periods(w: &mut Watcher, ms: i64) -> Vec<(i64, i64, Option<u64>, Ended)> {
        written(w, ms).1.into_iter().map(|p| (p.start, p.stop, p.run, p.ended)).collect()
    }

    #[test]
    fn shell_windows_do_not_interrupt() {
        let mut w = watcher(|_| {});
        let id = show(&mut w, &app(1, "a.exe"), 0);
        w.covered(false, at(1000));
        assert_eq!(show(&mut w, &app(1, "a.exe"), 2000), None, "known already");
        assert_eq!(periods(&mut w, 3000), [(0, 3000, id, Unfinished)]);
    }

    #[test]
    fn the_last_window_closing_ends_the_period() {
        let mut w = watcher(|_| {});
        let id = show(&mut w, &app(1, "a.exe"), 0);
        w.covered(true, at(1000));
        assert_eq!(periods(&mut w, 3000), [(0, 1000, id, Closed)]);
    }

    #[test]
    fn a_program_that_ends_is_closed() {
        let mut w = watcher(|_| {});
        let a = show(&mut w, &app(1, "a.exe"), 0).unwrap();
        let b = show(&mut w, &app(2, "b.exe"), 1000).unwrap();
        w.program_ended(a, at(1500));
        w.program_ended(b, at(2000));
        let (runs, periods, _) = written(&mut w, 3000);
        assert_eq!(runs.iter().map(|r| r.closed).collect::<Vec<_>>(), [Some(1500), Some(2000)]);
        assert_eq!((periods[1].stop, periods[1].ended), (2000, Closed));
        // The same number can be given to a new program later.
        assert!(show(&mut w, &app(1, "a.exe"), 4000).is_some());
    }

    #[test]
    fn away_is_dated_back_and_ends_on_return() {
        let mut w = watcher(|_| {});
        let id = show(&mut w, &app(1, "a.exe"), 0);
        assert_eq!(w.presence(10_000, at(20_000)), Presence::LookIn(290_000));
        assert_eq!(w.presence(10_000, at(310_000)), Presence::Listen);
        assert_eq!(w.heard(false, 10_000, at(311_000)), Presence::Away);
        assert_eq!(periods(&mut w, 312_000), [(0, 10_000, id, Away)]);
        // A window that opens by itself does not bring the user back.
        assert!(!w.returned(10_000));
        // Nor does the difference between two clocks.
        assert!(!w.returned(10_016));
        assert_eq!(show(&mut w, &app(2, "b.exe"), 320_000), None);
        assert_eq!(periods(&mut w, 321_000), []);
        assert!(w.returned(400_000));
        show(&mut w, &app(1, "a.exe"), 400_000);
        assert_eq!(periods(&mut w, 401_000), [(400_000, 401_000, id, Unfinished)]);
    }

    #[test]
    fn sound_keeps_the_user_present() {
        let mut w = watcher(|_| {});
        let id = show(&mut w, &app(1, "a.exe"), 0);
        assert_eq!(w.presence(0, at(300_000)), Presence::Listen);
        assert_eq!(w.heard(true, 0, at(300_000)), Presence::LookIn(MINUTE));
        // Two hours of film, then silence.
        assert_eq!(w.presence(0, at(7_200_000)), Presence::Listen);
        assert_eq!(w.heard(true, 0, at(7_200_000)), Presence::LookIn(MINUTE));
        assert_eq!(w.presence(0, at(7_260_000)), Presence::Listen);
        assert_eq!(w.heard(false, 0, at(7_260_000)), Presence::LookIn(MINUTE));
        assert_eq!(w.heard(false, 0, at(7_500_000)), Presence::Away);
        assert_eq!(periods(&mut w, 7_600_000), [(0, 7_200_000, id, Away)]);
    }

    #[test]
    fn input_while_listening_is_not_away() {
        let mut w = watcher(|_| {});
        show(&mut w, &app(1, "a.exe"), 0);
        assert_eq!(w.presence(0, at(300_000)), Presence::Listen);
        assert_eq!(w.heard(false, 300_500, at(301_000)), Presence::LookIn(299_500));
    }

    #[test]
    fn locked_beats_the_front_window() {
        let mut w = watcher(|_| {});
        let id = show(&mut w, &app(1, "a.exe"), 0);
        w.locked(true, at(1000));
        show(&mut w, &app(2, "b.exe"), 2000);
        assert_eq!(w.presence(0, at(900_000)), Presence::LookIn(MINUTE));
        assert_eq!(periods(&mut w, 3000), [(0, 1000, id, Locked)]);
        w.locked(false, at(4000));
        show(&mut w, &app(1, "a.exe"), 4000);
        assert_eq!(periods(&mut w, 5000), [(4000, 5000, id, Unfinished)]);
    }

    #[test]
    fn unannounced_sleep_is_left_out() {
        let mut w = watcher(|_| {});
        let id = show(&mut w, &app(1, "a.exe"), 0);
        assert!(!w.slept(Now { at: at(0), awake: 0 }));
        assert!(!w.slept(Now { at: at(60_000), awake: 59_990 }));
        // An hour asleep after 20 more seconds of use.
        assert!(w.slept(Now { at: at(3_680_000), awake: 79_990 }));
        assert_eq!(periods(&mut w, 3_680_000), [(0, 80_000, id, Sleep)]);
        assert!(!w.slept(Now { at: at(3_690_000), awake: 89_990 }));
    }

    #[test]
    fn excepting_the_app_in_front_stops_it_now() {
        let mut w = watcher(|_| {});
        let a = app(1, "A.exe");
        let id = show(&mut w, &a, 0);
        let mut s = w.settings.clone();
        s.except("a.EXE", true);
        w.change(s, at(5000));
        assert_eq!(show(&mut w, &a, 5000), None);
        assert_eq!(periods(&mut w, 6000), [(0, 5000, id, Switched), (5000, 6000, None, Unfinished)]);
        // One that is excepted from the start never reaches the database.
        let mut w = watcher(|s| s.except("a.exe", true));
        show(&mut w, &a, 0);
        assert!(written(&mut w, 1000).0.is_empty());
    }

    #[test]
    fn files_only_when_allowed() {
        let title = |f: &str| format!("{f} - Notepad");
        let note = app(1, "notepad.exe");
        let mut w = watcher(|_| {});
        show(&mut w, &note, 0);
        assert!(!w.wants_title());
        w.shown(&title("x.txt"), None, at(0));
        assert!(written(&mut w, 1000).2.is_empty());

        let mut w = watcher(|s| s.files = true);
        show(&mut w, &note, 0);
        assert!(w.wants_title());
        w.shown(&title("x.txt"), Some(3), at(0));
        w.change(UsageSettings { files: false, ..w.settings.clone() }, at(2000));
        let (_, _, d) = written(&mut w, 9000);
        assert_eq!((d.len(), d[0].text.as_str(), d[0].page, d[0].stop), (1, "x.txt", Some(3), 2000));
        show(&mut w, &app(2, "chrome.exe"), 9000);
        assert!(!w.wants_title());
    }

    #[test]
    fn failed_writes_are_kept_and_limited() {
        let mut w = watcher(|_| {});
        let (a, b) = (app(1, "a.exe"), app(2, "b.exe"));
        for i in 0..3 {
            show(&mut w, if i % 2 == 0 { &a } else { &b }, i * 10);
            assert!(w.flush(at(i * 10 + 5), i64::MAX, |_, _, _| Err(Fault::new(5, "busy"))).is_err());
        }
        assert!(w.has_news());
        let (runs, periods, _) = written(&mut w, 30);
        assert_eq!((runs.len(), periods.len()), (2, 3));
        assert_eq!([periods[0].stop, periods[1].stop, periods[2].stop], [10, 20, 30]);
        w.finish(Quit, at(40));
        assert_eq!(written(&mut w, 40).1.len(), 1);
        assert!(!w.has_news());

        for i in 0..12_000 {
            show(&mut w, if i % 2 == 0 { &a } else { &b }, 100 + i);
        }
        assert!(w.flush(at(20_000), i64::MAX, |_, _, _| Err(Fault::new(5, "busy"))).is_err());
        let kept = written(&mut w, 20_000).1;
        assert_eq!((kept.len(), kept.last().unwrap().stop), (MOST_ROWS, 20_000));
    }

    /// A new, empty database knows nothing about programs that are still open.
    #[test]
    fn a_new_database_learns_about_open_programs() {
        let mut w = watcher(|_| {});
        show(&mut w, &app(1, "a.exe"), 0);
        written(&mut w, 10);
        assert!(written(&mut w, 20).0.is_empty());
        w.tell_all_runs();
        assert_eq!(written(&mut w, 30).0.len(), 1);
    }

    #[test]
    fn deleting_starts_a_fresh_period() {
        let mut w = watcher(|_| {});
        let id = show(&mut w, &app(1, "a.exe"), 0);
        w.forget_unwritten(at(50_000));
        show(&mut w, &app(1, "a.exe"), 50_000);
        let (runs, periods, _) = written(&mut w, 51_000);
        assert_eq!((runs.len(), periods.len()), (1, 1));
        assert_eq!((periods[0].start, periods[0].run), (50_000, id));
    }
}
