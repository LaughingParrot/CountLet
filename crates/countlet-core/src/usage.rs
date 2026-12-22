//! The rules of the usage timeline: which app was in front, from when until when, and why it ended.

/// One moment on two clocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    /// UTC in milliseconds. The user can change it.
    pub wall: i64,
    /// Milliseconds since Windows started. Only goes forward, so lengths come from it.
    pub up: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    Unfinished,
    Switched,
    Closed,
    Away,
    Locked,
    Sleep,
    Paused,
    Off,
    Quit,
}

impl Ended {
    pub fn code(self) -> &'static str {
        match self {
            Ended::Unfinished => "unfinished",
            Ended::Switched => "switched",
            Ended::Closed => "closed",
            Ended::Away => "away",
            Ended::Locked => "locked",
            Ended::Sleep => "sleep",
            Ended::Paused => "paused",
            Ended::Off => "off",
            Ended::Quit => "quit",
        }
    }
}

/// The app in front. `run` stands for one running program; `None` is an app the user excepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Front {
    pub run: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Period {
    pub key: u64,
    pub start: i64,
    pub stop: i64,
    pub run: Option<u64>,
    pub ended: Ended,
}

/// A file, and perhaps its page, shown during a period.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detail {
    pub key: u64,
    /// The key of the period it belongs to.
    pub period: u64,
    pub start: i64,
    pub stop: i64,
    pub text: String,
    pub page: Option<u32>,
}

/// A period or detail that may still change, and what the database knows of it.
struct Entry<T> {
    row: T,
    /// Its start on the clock that only goes forward.
    up: i64,
    /// Given out at least once, so a row for it may exist.
    given: bool,
    /// Changed since it was last given out.
    news: bool,
}

impl<T> Entry<T> {
    fn new(row: T, at: Stamp) -> Self {
        Entry { row, up: at.up, given: false, news: true }
    }

    /// Never negative, whatever the user does to the clock.
    fn length(&self, at: Stamp) -> i64 {
        (at.up - self.up).max(0)
    }
}

/// Turns "this app is in front now" into periods.
#[derive(Default)]
pub struct Tracker {
    next_key: u64,
    open: Option<Entry<Period>>,
    /// The details of the open period. Kept until it ends, because an end can be dated back.
    shown: Vec<Entry<Detail>>,
    /// The last of `shown` is still in front.
    showing: bool,
    periods: Vec<Period>,
    details: Vec<Detail>,
}

impl Tracker {
    pub fn new() -> Self {
        Self::default()
    }

    fn key(&mut self) -> u64 {
        self.next_key += 1;
        self.next_key
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    pub fn front(&mut self, f: Front, old_window_gone: bool, at: Stamp) {
        if self.open.as_ref().is_some_and(|o| o.row.run == f.run) {
            return;
        }
        self.stop(if old_window_gone { Ended::Closed } else { Ended::Switched }, at);
        let row = Period { key: self.key(), start: at.wall, stop: at.wall, run: f.run, ended: Ended::Unfinished };
        self.open = Some(Entry::new(row, at));
    }

    /// Nothing is in front until the next `front`. `at` may lie in the past.
    pub fn stop(&mut self, why: Ended, at: Stamp) {
        let Some(mut p) = self.open.take() else { return };
        self.close_detail(at);
        for mut d in std::mem::take(&mut self.shown) {
            let limit = d.row.start + d.length(at);
            if d.row.stop > limit {
                d.row.stop = limit;
                d.news = true;
            }
            if d.news && (d.given || d.row.stop > d.row.start) {
                self.details.push(d.row);
            }
        }
        p.row.stop = p.row.start + p.length(at);
        p.row.ended = why;
        if p.given || p.row.stop > p.row.start {
            self.periods.push(p.row);
        }
    }

    /// The file in front, or nothing. Ignored while no app, or an excepted one, is in front.
    pub fn detail(&mut self, d: Option<(String, Option<u32>)>, at: Stamp) {
        let Some(period) = self.open.as_ref().filter(|p| p.row.run.is_some()).map(|p| p.row.key) else { return };
        let same = match (&d, self.shown.last().filter(|_| self.showing)) {
            (Some((text, page)), Some(now)) => now.row.text == *text && now.row.page == *page,
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        self.close_detail(at);
        if let Some((text, page)) = d {
            let row = Detail { key: self.key(), period, start: at.wall, stop: at.wall, text, page };
            self.shown.push(Entry::new(row, at));
            self.showing = true;
        }
    }

    fn close_detail(&mut self, at: Stamp) {
        if !std::mem::take(&mut self.showing) {
            return;
        }
        if let Some(d) = self.shown.last_mut() {
            d.row.stop = d.row.start + d.length(at);
            d.news = true;
        }
    }

    /// Everything that changed since the last call. What is still open comes too, up to now,
    /// and again later under the same key.
    pub fn take(&mut self, at: Stamp) -> (Vec<Period>, Vec<Detail>) {
        let mut periods = std::mem::take(&mut self.periods);
        let mut details = std::mem::take(&mut self.details);
        if let Some(p) = &mut self.open {
            p.row.stop = p.row.start + p.length(at);
            p.given = true;
            periods.push(p.row.clone());
        }
        let last = self.shown.len().wrapping_sub(1);
        for (i, d) in self.shown.iter_mut().enumerate() {
            if self.showing && i == last {
                d.row.stop = d.row.start + d.length(at);
                d.news = true;
            }
            if std::mem::take(&mut d.news) {
                d.given = true;
                details.push(d.row.clone());
            }
        }
        (periods, details)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Front = Front { run: Some(1) };
    const B: Front = Front { run: Some(2) };
    const EXCEPTED: Front = Front { run: None };

    fn at(ms: i64) -> Stamp {
        Stamp { wall: ms, up: ms }
    }

    fn file(name: &str) -> Option<(String, Option<u32>)> {
        Some((name.into(), None))
    }

    /// Start, stop, program and reason of every period since the last look.
    fn periods(t: &mut Tracker, now: i64) -> Vec<(i64, i64, Option<u64>, Ended)> {
        t.take(at(now)).0.into_iter().map(|p| (p.start, p.stop, p.run, p.ended)).collect()
    }

    fn details(t: &mut Tracker, now: i64) -> Vec<(String, i64, i64)> {
        t.take(at(now)).1.into_iter().map(|d| (d.text, d.start, d.stop)).collect()
    }

    #[test]
    fn switching_ends_one_period_and_starts_the_next() {
        let mut t = Tracker::new();
        t.front(A, false, at(0));
        t.front(B, false, at(5000));
        assert_eq!(
            periods(&mut t, 7000),
            [(0, 5000, Some(1), Ended::Switched), (5000, 7000, Some(2), Ended::Unfinished)]
        );
    }

    #[test]
    fn another_window_of_the_same_app_is_not_a_switch() {
        let mut t = Tracker::new();
        t.front(A, false, at(0));
        t.front(A, false, at(3000));
        t.front(B, false, at(5000));
        assert_eq!(periods(&mut t, 5000)[0], (0, 5000, Some(1), Ended::Switched));
    }

    #[test]
    fn a_closed_window_is_named_as_the_reason() {
        let mut t = Tracker::new();
        t.front(A, false, at(0));
        t.front(B, true, at(10));
        assert_eq!(periods(&mut t, 10)[0], (0, 10, Some(1), Ended::Closed));
    }

    #[test]
    fn coming_back_is_a_new_period() {
        let mut t = Tracker::new();
        for (i, f) in [A, B, A].into_iter().enumerate() {
            t.front(f, false, at(i as i64 * 10));
        }
        let (p, _) = t.take(at(30));
        assert_eq!(p.iter().map(|p| p.run).collect::<Vec<_>>(), [Some(1), Some(2), Some(1)]);
        assert!(p[0].key != p[2].key);
    }

    #[test]
    fn an_excepted_app_leaves_only_a_gap() {
        let mut t = Tracker::new();
        t.front(EXCEPTED, false, at(0));
        t.detail(file("secret.txt"), at(10));
        t.stop(Ended::Quit, at(20));
        let (p, d) = t.take(at(20));
        assert_eq!((p.len(), p[0].run, d.len()), (1, None, 0));
    }

    #[test]
    fn excepting_the_app_in_front_ends_its_period() {
        let mut t = Tracker::new();
        t.front(A, false, at(0));
        t.detail(file("x"), at(0));
        t.front(EXCEPTED, false, at(4000));
        let (p, d) = t.take(at(9000));
        assert_eq!((p[0].stop, p[1].start, p[1].run), (4000, 4000, None));
        assert_eq!((d.len(), d[0].stop, d[0].period), (1, 4000, p[0].key));
    }

    #[test]
    fn away_counts_from_the_last_input() {
        let mut t = Tracker::new();
        t.front(A, false, at(0));
        assert_eq!(periods(&mut t, 120_000)[0].1, 120_000);
        t.stop(Ended::Away, at(60_000));
        assert_eq!(periods(&mut t, 360_000), [(0, 60_000, Some(1), Ended::Away)]);
    }

    #[test]
    fn a_stop_before_the_start_gives_no_period() {
        let mut t = Tracker::new();
        t.front(A, false, at(5000));
        t.stop(Ended::Away, at(4000));
        assert_eq!(periods(&mut t, 9000), []);
    }

    /// Its row exists already, so it must be told that it has no length.
    #[test]
    fn a_saved_period_dated_back_before_its_start_becomes_empty() {
        let mut t = Tracker::new();
        t.front(A, false, at(5000));
        t.take(at(60_000));
        t.stop(Ended::Away, at(4000));
        assert_eq!(periods(&mut t, 90_000), [(5000, 5000, Some(1), Ended::Away)]);
    }

    #[test]
    fn changing_the_clock_does_not_change_lengths() {
        for jump in [3_600_000, -3_600_000] {
            let mut t = Tracker::new();
            t.front(A, false, Stamp { wall: 10_000_000, up: 0 });
            t.front(B, false, Stamp { wall: 10_000_000 + jump, up: 1000 });
            let (p, _) = t.take(Stamp { wall: 10_000_000 + jump, up: 1000 });
            assert_eq!(p[0].stop - p[0].start, 1000);
            assert_eq!(p[1].start, 10_000_000 + jump);
        }
    }

    #[test]
    fn an_open_period_is_saved_and_later_replaced() {
        let mut t = Tracker::new();
        t.front(A, false, at(0));
        let first = t.take(at(100)).0.remove(0);
        let second = t.take(at(200)).0.remove(0);
        t.front(B, false, at(300));
        let last = t.take(at(300)).0.remove(0);
        assert!(first.key == second.key && second.key == last.key);
        assert_eq!([first.ended, second.ended, last.ended], [Ended::Unfinished, Ended::Unfinished, Ended::Switched]);
        assert_eq!([first.stop, second.stop, last.stop], [100, 200, 300]);
    }

    #[test]
    fn nothing_new_gives_nothing() {
        let mut t = Tracker::new();
        t.front(A, false, at(0));
        t.stop(Ended::Locked, at(5));
        t.stop(Ended::Quit, at(6));
        assert_eq!(periods(&mut t, 6), [(0, 5, Some(1), Ended::Locked)]);
        assert_eq!(t.take(at(7)), (vec![], vec![]));
    }

    #[test]
    fn details_follow_the_app() {
        let mut t = Tracker::new();
        t.detail(file("too early"), at(0));
        t.front(A, false, at(0));
        t.detail(file("x"), at(1000));
        t.detail(file("y"), at(2000));
        t.front(B, false, at(3000));
        assert_eq!(details(&mut t, 4000), [("x".into(), 1000, 2000), ("y".into(), 2000, 3000)]);
    }

    #[test]
    fn the_same_detail_again_changes_nothing() {
        let mut t = Tracker::new();
        t.front(A, false, at(0));
        t.detail(file("x"), at(0));
        t.detail(file("x"), at(500));
        t.stop(Ended::Quit, at(900));
        assert_eq!(details(&mut t, 900), [("x".into(), 0, 900)]);
    }

    /// A slide show can change files by itself after the user has left.
    #[test]
    fn details_after_the_user_left_are_shortened_too() {
        let mut t = Tracker::new();
        t.front(A, false, at(0));
        t.detail(file("x"), at(0));
        t.detail(file("y"), at(2000));
        t.take(at(2500));
        t.detail(file("z"), at(3000));
        t.stop(Ended::Away, at(1500));
        assert_eq!(details(&mut t, 9000), [("x".into(), 0, 1500), ("y".into(), 2000, 2000)]);
    }
}
