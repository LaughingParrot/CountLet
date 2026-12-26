//! The decisions of usage tracking. News comes in as values, so nothing here needs real windows.

use super::store::{Break, Fault, Rest, RunInfo};
use countlet_core::{
    browser::Shown,
    care::Front as InFront,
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
    /// It is CountLet.
    own: bool,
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
    /// Going on now, with their start on the clock that only goes forward.
    resting: Vec<(Break, i64)>,
    /// When the last sleep ended, on the same clock.
    woken: i64,
    /// The website, page of the browser or private window in front, if it may be recorded. See `Shown::key`.
    site: Option<String>,
    /// How often the time in front has ended, and when it last did, on the clock that only goes forward.
    stops: (u64, i64),
    // Not written yet.
    untold: BTreeSet<u64>,
    periods: BTreeMap<u64, Period>,
    details: BTreeMap<u64, Detail>,
    breaks: Vec<Break>,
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
            resting: Vec::new(),
            woken: i64::MIN / 2,
            site: None,
            stops: (0, 0),
            untold: BTreeSet::new(),
            periods: BTreeMap::new(),
            details: BTreeMap::new(),
            breaks: Vec::new(),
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

    /// Whether that is CountLet itself.
    pub fn is_own(&self) -> bool {
        self.current.as_ref().is_some_and(|c| c.own)
    }

    /// The same for the health reminders. They are never about the time in CountLet itself.
    pub fn in_front(&self) -> Option<InFront> {
        let c = self.current.as_ref()?;
        Some(InFront { exe: c.exe.clone(), counted: c.run.is_some() && !c.own, site: self.site.clone().filter(|_| c.run.is_some()) })
    }

    pub fn stops(&self) -> (u64, i64) {
        self.stops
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
        if self.current.as_ref().is_none_or(|c| c.run != run) {
            self.site = None;
        }
        self.current = Some(Current { exe: app.exe.clone(), run, own: app.pid == std::process::id() });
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
            if !self.settings.is_excepted(&r.exe) {
                r.closed = Some(at.wall);
                self.untold.insert(run);
            } else if !self.untold.contains(&run) {
                self.runs.remove(&run);
            }
        }
        if self.current.as_ref().is_some_and(|c| c.run == Some(run)) {
            self.finish(Ended::Closed, at);
        }
    }

    pub fn finish(&mut self, why: Ended, at: Stamp) {
        self.tracker.stop(why, at);
        self.current = None;
        self.site = None;
        self.stops = (self.stops.0 + 1, at.up);
    }

    /// What the browser in front shows. Written down only with the user's consent.
    pub fn shows(&mut self, shown: Option<Shown>, at: Stamp) {
        let shown = shown.filter(|s| self.settings.records(s));
        self.site = shown.as_ref().map(Shown::key);
        self.tracker.detail(shown, at);
    }

    pub fn change(&mut self, settings: UsageSettings, at: Stamp) {
        if let Some(c) = self.current.as_mut().filter(|c| settings.is_excepted(&c.exe)) {
            c.run = None;
            self.tracker.front(Front { run: None }, false, at);
        }
        self.settings = settings;
        self.site = self.site.take().filter(|s| Shown::from_key(s).is_some_and(|s| self.settings.records(&s)));
    }

    pub fn locked(&mut self, yes: bool, at: Stamp) {
        self.locked = yes;
        if yes {
            self.finish(Ended::Locked, at);
            self.rest(Rest::Locked, at);
        } else {
            self.away = None;
            self.rested(Rest::Locked, at);
        }
    }

    /// Windows announces that the computer goes to sleep.
    pub fn sleeps(&mut self, at: Stamp) {
        self.finish(Ended::Sleep, at);
        // The news can arrive only after waking up. By then the clocks have shown that sleep.
        if at.up - self.woken > SLEPT {
            self.rest(Rest::Sleep, at);
        }
    }

    pub fn woke(&mut self, at: Stamp) {
        if self.rested(Rest::Sleep, at) {
            self.woken = at.up;
        }
    }

    fn rest(&mut self, kind: Rest, at: Stamp) {
        if !self.resting.iter().any(|(b, _)| b.kind == kind) {
            let new = Break { kind, start: at.wall, stop: None };
            self.breaks.push(new.clone());
            self.resting.push((new, at.up));
        }
    }

    /// False if there was none.
    fn rested(&mut self, kind: Rest, at: Stamp) -> bool {
        let Some(i) = self.resting.iter().position(|(b, _)| b.kind == kind) else { return false };
        let (mut b, up) = self.resting.swap_remove(i);
        self.breaks.retain(|old| *old != b);
        b.stop = Some(b.start + (at.up - up).max(0));
        self.breaks.push(b);
        true
    }

    /// True after a sleep that Windows did not announce. The time asleep is left out.
    pub fn slept(&mut self, now: Now) -> bool {
        let Some(last) = self.last.replace(now) else { return false };
        let awake = (now.awake - last.awake).max(0);
        if now.at.up - last.at.up - awake <= SLEPT {
            return false;
        }
        let start = Stamp { wall: last.at.wall + awake, up: last.at.up + awake };
        self.finish(Ended::Sleep, start);
        self.rest(Rest::Sleep, start);
        self.woke(now.at);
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
        self.tracker.is_busy() || !(self.untold.is_empty() && self.periods.is_empty() && self.details.is_empty() && self.breaks.is_empty())
    }

    /// `input` is the last sign of the user, or `i64::MAX` if nothing can be dated back any more.
    /// Hands over everything new. What could not be written is kept for the next time.
    pub fn flush(
        &mut self,
        at: Stamp,
        input: i64,
        write: impl FnOnce(&[RunInfo], &[Period], &[Detail], &[Break]) -> Result<(), Fault>,
    ) -> Result<(), Fault> {
        self.show_untold(at, input, write)?;
        self.forget_told();
        Ok(())
    }

    /// Shows everything that is not written yet, up to this moment. It stays to be written.
    pub fn show_untold<T>(
        &mut self,
        at: Stamp,
        input: i64,
        look: impl FnOnce(&[RunInfo], &[Period], &[Detail], &[Break]) -> T,
    ) -> T {
        let (periods, details) = self.tracker.take(at, input.max(self.heard));
        self.periods.extend(periods.into_iter().map(|p| (p.key, p)));
        self.details.extend(details.into_iter().map(|d| (d.key, d)));
        while self.periods.len() > MOST_ROWS {
            self.periods.pop_first();
        }
        while self.details.len() > MOST_ROWS {
            self.details.pop_first();
        }
        let extra = self.breaks.len().saturating_sub(MOST_ROWS);
        self.breaks.drain(..extra);
        let runs: Vec<_> = self.untold.iter().filter_map(|id| self.runs.get(id).cloned()).collect();
        let periods: Vec<_> = self.periods.values().cloned().collect();
        let details: Vec<_> = self.details.values().cloned().collect();
        look(&runs, &periods, &details, &self.breaks)
    }

    fn forget_told(&mut self) {
        self.untold.clear();
        self.periods.clear();
        self.details.clear();
        self.breaks.clear();
        self.runs.retain(|_, r| r.closed.is_none());
    }

    /// Before data is deleted: the open period must not bring the deleted time back.
    pub fn forget_unwritten(&mut self, at: Stamp) {
        self.finish(Ended::Switched, at);
        self.tracker.take(at, i64::MAX);
        self.forget_told();
        let settings = &self.settings;
        self.open.retain(|(a, _)| !settings.is_excepted(&a.exe));
        self.runs.retain(|_, r| !settings.is_excepted(&r.exe));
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
        w.flush(at(ms), i64::MAX, |r, p, d, _| {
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

    /// Its window counts as an app of its own, but no reminder, limit or focus is about it.
    #[test]
    fn countlet_itself_ends_the_app_before() {
        let mut w = watcher(|_| {});
        let a = show(&mut w, &app(1, "a.exe"), 0);
        assert!(!w.is_own());
        let own = show(&mut w, &app(std::process::id(), "CountLet.exe"), 1000);
        assert!(w.is_own() && w.in_front().is_some_and(|f| !f.counted));
        show(&mut w, &app(1, "a.exe"), 5000);
        assert!(!w.is_own());
        assert_eq!(periods(&mut w, 7000), [(0, 1000, a, Switched), (1000, 5000, own, Switched), (5000, 7000, a, Unfinished)]);
    }

    #[test]
    fn what_the_reminders_see() {
        let mut w = watcher(|s| (s.sites, s.private) = (true, true));
        w.settings.hidden_apps.add("secret.exe");
        assert_eq!(w.in_front(), None);
        show(&mut w, &app(1, "b.exe"), 0);
        w.shows(Some(Shown::Site("a.example".into())), at(10));
        let seen = |exe: &str, counted, site: Option<&str>| Some(InFront { exe: exe.into(), counted, site: site.map(Into::into) });
        assert_eq!(w.in_front(), seen("b.exe", true, Some("a.example")));
        w.shows(Some(Shown::Private), at(20));
        assert_eq!(w.in_front(), seen("b.exe", true, Some("private:windows")), "all of them are one");
        w.shows(Some(Shown::Site("a.example".into())), at(30));
        show(&mut w, &app(2, "secret.exe"), 40);
        assert_eq!(w.in_front(), seen("secret.exe", false, None));
        let before = w.stops().0;
        w.locked(true, at(50));
        assert_eq!((w.in_front(), w.stops()), (None, (before + 1, 50)));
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
    fn nothing_more_is_written_about_an_excepted_app() {
        let mut w = watcher(|_| {});
        let a = show(&mut w, &app(1, "a.exe"), 0).unwrap();
        let b = show(&mut w, &app(2, "b.exe"), 1000).unwrap();
        written(&mut w, 1500);
        let mut s = UsageSettings { on: true, ..Default::default() };
        s.hidden_apps.add("a.exe");
        w.change(s, at(2000));
        // Its data is deleted. Only the other open app is told again.
        w.forget_unwritten(at(2500));
        assert_eq!(written(&mut w, 2600).0.iter().map(|r| r.id).collect::<Vec<_>>(), [b]);
        w.program_ended(a, at(3000));
        assert_eq!(written(&mut w, 3500).0, []);
        // Allowed again, it starts anew.
        w.change(UsageSettings { on: true, ..Default::default() }, at(4000));
        assert!(show(&mut w, &app(1, "a.exe"), 4000).is_some());
    }

    #[test]
    fn the_end_of_an_excepted_app_is_not_written() {
        let mut w = watcher(|_| {});
        let a = show(&mut w, &app(1, "a.exe"), 0).unwrap();
        written(&mut w, 500);
        let mut s = UsageSettings { on: true, ..Default::default() };
        s.hidden_apps.add("a.exe");
        w.change(s, at(1000));
        w.program_ended(a, at(2000));
        assert_eq!(written(&mut w, 3000).0, []);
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
        s.hidden_apps.add("a.EXE");
        w.change(s, at(5000));
        assert_eq!(show(&mut w, &a, 5000), None);
        assert_eq!(periods(&mut w, 6000), [(0, 5000, id, Switched), (5000, 6000, None, Unfinished)]);
        // One that is excepted from the start never reaches the database.
        let mut w = watcher(|s| s.hidden_apps.add("a.exe"));
        show(&mut w, &a, 0);
        assert!(written(&mut w, 1000).0.is_empty());
    }

    #[test]
    fn failed_writes_are_kept_and_limited() {
        let mut w = watcher(|_| {});
        let (a, b) = (app(1, "a.exe"), app(2, "b.exe"));
        for i in 0..3 {
            show(&mut w, if i % 2 == 0 { &a } else { &b }, i * 10);
            assert!(w.flush(at(i * 10 + 5), i64::MAX, |_, _, _, _| Err(Fault::new(5, "busy"))).is_err());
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
        assert!(w.flush(at(20_000), i64::MAX, |_, _, _, _| Err(Fault::new(5, "busy"))).is_err());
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

    fn breaks(w: &mut Watcher, ms: i64) -> Vec<(Rest, i64, Option<i64>)> {
        let mut all = Vec::new();
        w.flush(at(ms), i64::MAX, |_, _, _, b| {
            all = b.iter().map(|b| (b.kind, b.start, b.stop)).collect();
            Ok(())
        })
        .unwrap();
        all
    }

    #[test]
    fn a_lock_is_saved_with_both_ends() {
        let mut w = watcher(|_| {});
        w.locked(true, at(1000));
        assert!(w.has_news());
        // Switching the Windows user reports it twice.
        w.locked(true, at(1200));
        assert_eq!(breaks(&mut w, 1300), [(Rest::Locked, 1000, None)]);
        assert!(!w.has_news());
        // The clock was changed meanwhile, so the length comes from the other one.
        w.locked(false, Stamp { wall: 5, up: 61_000 });
        w.locked(false, at(61_500));
        assert_eq!(breaks(&mut w, 62_000), [(Rest::Locked, 1000, Some(61_000))]);
        assert_eq!(breaks(&mut w, 63_000), []);
    }

    #[test]
    fn a_lock_while_away_is_saved_too() {
        let mut w = watcher(|_| {});
        show(&mut w, &app(1, "a.exe"), 0);
        assert_eq!(w.heard(false, 0, at(300_000)), Presence::Away);
        w.locked(true, at(600_000));
        assert_eq!(breaks(&mut w, 600_000), [(Rest::Locked, 600_000, None)]);
    }

    #[test]
    fn an_announced_sleep_is_saved_once() {
        let mut w = watcher(|_| {});
        w.slept(Now { at: at(0), awake: 0 });
        w.sleeps(at(1000));
        assert_eq!(breaks(&mut w, 1000), [(Rest::Sleep, 1000, None)]);
        // The clocks show it before Windows reports the end.
        assert!(w.slept(Now { at: at(3_600_000), awake: 1100 }));
        w.woke(at(3_600_010));
        assert_eq!(breaks(&mut w, 3_600_020), [(Rest::Sleep, 1000, Some(3_600_000))]);
        // Too short for the clocks to show.
        w.sleeps(at(3_700_000));
        w.woke(at(3_701_000));
        assert_eq!(breaks(&mut w, 3_701_000), [(Rest::Sleep, 3_700_000, Some(3_701_000))]);
    }

    #[test]
    fn a_sleep_announced_too_late_is_saved_once() {
        let mut w = watcher(|_| {});
        w.slept(Now { at: at(0), awake: 0 });
        assert!(w.slept(Now { at: at(3_600_000), awake: 500 }));
        w.sleeps(at(3_600_001));
        w.woke(at(3_600_002));
        assert_eq!(breaks(&mut w, 3_600_100), [(Rest::Sleep, 500, Some(3_600_000))]);
    }

    #[test]
    fn breaks_wait_for_a_working_database() {
        let mut w = watcher(|_| {});
        w.locked(true, at(1000));
        assert!(w.flush(at(1000), i64::MAX, |_, _, _, _| Err(Fault::new(5, "busy"))).is_err());
        w.locked(false, at(2000));
        assert_eq!(breaks(&mut w, 2000), [(Rest::Locked, 1000, Some(2000))]);
        w.locked(true, at(3000));
        w.forget_unwritten(at(3500));
        assert_eq!(breaks(&mut w, 3500), []);
    }
}
