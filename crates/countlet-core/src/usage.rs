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

/// One period with everything shown during it.
struct Stretch {
    period: Entry<Period>,
    details: Vec<Entry<Detail>>,
    /// The last detail is still in front.
    showing: bool,
    /// Its end, on the clock that only goes forward.
    end: i64,
}

impl Stretch {
    fn close_detail(&mut self, at: Stamp) {
        if std::mem::take(&mut self.showing) {
            if let Some(d) = self.details.last_mut() {
                d.row.stop = d.row.start + d.length(at);
                d.news = true;
            }
        }
    }

    fn end(&mut self, why: Ended, at: Stamp) {
        self.close_detail(at);
        for d in &mut self.details {
            let limit = d.row.start + d.length(at);
            if d.row.stop > limit {
                d.row.stop = limit;
                d.news = true;
            }
        }
        let p = &mut self.period;
        p.row.stop = p.row.start + p.length(at);
        p.row.ended = why;
        p.news = true;
        self.end = at.up;
    }

    /// A row without length matters only if it was given out before.
    fn matters(&self) -> bool {
        self.period.given || self.period.row.stop > self.period.row.start
    }

    fn new_details(&mut self) -> Vec<Detail> {
        let mut new = Vec::new();
        for d in &mut self.details {
            if std::mem::take(&mut d.news) && (d.given || d.row.stop > d.row.start) {
                d.given = true;
                new.push(d.row.clone());
            }
        }
        new
    }
}

/// Turns "this app is in front now" into periods.
#[derive(Default)]
pub struct Tracker {
    next_key: u64,
    open: Option<Stretch>,
    /// Ended, but not given out as final yet.
    ended: Vec<Stretch>,
}

impl Tracker {
    pub fn new() -> Self {
        Self::default()
    }

    fn key(&mut self) -> u64 {
        self.next_key += 1;
        self.next_key
    }

    /// Something is in front, or has not been given out as final.
    pub fn is_busy(&self) -> bool {
        self.open.is_some() || !self.ended.is_empty()
    }

    pub fn front(&mut self, f: Front, old_window_gone: bool, at: Stamp) {
        if self.open.as_ref().is_some_and(|o| o.period.row.run == f.run) {
            return;
        }
        self.stop(if old_window_gone { Ended::Closed } else { Ended::Switched }, at);
        let row = Period { key: self.key(), start: at.wall, stop: at.wall, run: f.run, ended: Ended::Unfinished };
        self.open = Some(Stretch { period: Entry::new(row, at), details: Vec::new(), showing: false, end: at.up });
    }

    /// Nothing is in front until the next `front`. `at` may lie in the past, even before
    /// the last change of app, because windows can come to the front by themselves.
    pub fn stop(&mut self, why: Ended, at: Stamp) {
        let Some(mut open) = self.open.take() else { return };
        open.end(why, at);
        for s in self.ended.iter_mut().filter(|s| s.end > at.up) {
            s.end(why, at);
        }
        self.ended.push(open);
        self.ended.retain(Stretch::matters);
    }

    /// The file in front, or nothing. Ignored while no app, or an excepted one, is in front.
    pub fn detail(&mut self, d: Option<(String, Option<u32>)>, at: Stamp) {
        let key = self.key();
        let Some(open) = self.open.as_mut().filter(|o| o.period.row.run.is_some()) else { return };
        let same = match (&d, open.details.last().filter(|_| open.showing)) {
            (Some((text, page)), Some(now)) => now.row.text == *text && now.row.page == *page,
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        open.close_detail(at);
        if let Some((text, page)) = d {
            let period = open.period.row.key;
            open.details.push(Entry::new(Detail { key, period, start: at.wall, stop: at.wall, text, page }, at));
            open.showing = true;
        }
    }

    /// Everything that changed since the last call. What is still open comes too, up to now,
    /// and again later under the same key.
    /// `sure`: the last sign of the user. What ended after it can still be dated back,
    /// so it is given out as unfinished until then.
    pub fn take(&mut self, at: Stamp, sure: i64) -> (Vec<Period>, Vec<Detail>) {
        let (mut periods, mut details) = (Vec::new(), Vec::new());
        self.ended.retain_mut(|s| {
            let done = s.end <= sure;
            if done || std::mem::take(&mut s.period.news) {
                s.period.given = true;
                let ended = if done { s.period.row.ended } else { Ended::Unfinished };
                periods.push(Period { ended, ..s.period.row.clone() });
            }
            details.extend(s.new_details());
            !done
        });
        if let Some(o) = &mut self.open {
            o.period.row.stop = o.period.row.start + o.period.length(at);
            o.period.given = true;
            periods.push(o.period.row.clone());
            if let Some(d) = o.details.last_mut().filter(|_| o.showing) {
                d.row.stop = d.row.start + d.length(at);
                d.news = true;
            }
            details.extend(o.new_details());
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
        t.take(at(now), i64::MAX).0.into_iter().map(|p| (p.start, p.stop, p.run, p.ended)).collect()
    }

    fn details(t: &mut Tracker, now: i64) -> Vec<(String, i64, i64)> {
        t.take(at(now), i64::MAX).1.into_iter().map(|d| (d.text, d.start, d.stop)).collect()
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
        let (p, _) = t.take(at(30), i64::MAX);
        assert_eq!(p.iter().map(|p| p.run).collect::<Vec<_>>(), [Some(1), Some(2), Some(1)]);
        assert!(p[0].key != p[2].key);
    }

    #[test]
    fn an_excepted_app_leaves_only_a_gap() {
        let mut t = Tracker::new();
        t.front(EXCEPTED, false, at(0));
        t.detail(file("secret.txt"), at(10));
        t.stop(Ended::Quit, at(20));
        let (p, d) = t.take(at(20), i64::MAX);
        assert_eq!((p.len(), p[0].run, d.len()), (1, None, 0));
    }

    #[test]
    fn excepting_the_app_in_front_ends_its_period() {
        let mut t = Tracker::new();
        t.front(A, false, at(0));
        t.detail(file("x"), at(0));
        t.front(EXCEPTED, false, at(4000));
        let (p, d) = t.take(at(9000), i64::MAX);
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
        t.take(at(60_000), i64::MAX);
        t.stop(Ended::Away, at(4000));
        assert_eq!(periods(&mut t, 90_000), [(5000, 5000, Some(1), Ended::Away)]);
    }

    #[test]
    fn changing_the_clock_does_not_change_lengths() {
        for jump in [3_600_000, -3_600_000] {
            let mut t = Tracker::new();
            t.front(A, false, Stamp { wall: 10_000_000, up: 0 });
            t.front(B, false, Stamp { wall: 10_000_000 + jump, up: 1000 });
            let (p, _) = t.take(Stamp { wall: 10_000_000 + jump, up: 1000 }, i64::MAX);
            assert_eq!(p[0].stop - p[0].start, 1000);
            assert_eq!(p[1].start, 10_000_000 + jump);
        }
    }

    #[test]
    fn an_open_period_is_saved_and_later_replaced() {
        let mut t = Tracker::new();
        t.front(A, false, at(0));
        let first = t.take(at(100), i64::MAX).0.remove(0);
        let second = t.take(at(200), i64::MAX).0.remove(0);
        t.front(B, false, at(300));
        let last = t.take(at(300), i64::MAX).0.remove(0);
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
        assert_eq!(t.take(at(7), i64::MAX), (vec![], vec![]));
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
        t.take(at(2500), i64::MAX);
        t.detail(file("z"), at(3000));
        t.stop(Ended::Away, at(1500));
        assert_eq!(details(&mut t, 9000), [("x".into(), 0, 1500), ("y".into(), 2000, 2000)]);
    }

    /// A window can come to the front by itself after the user has left.
    #[test]
    fn away_also_shortens_earlier_periods() {
        for look in [false, true] {
            let mut t = Tracker::new();
            t.front(A, false, at(0));
            t.detail(file("x"), at(10));
            t.front(B, false, at(4000));
            t.front(A, false, at(4500));
            if look {
                // The last input was at 1000, so nothing after it is certain.
                let (p, _) = t.take(at(4600), 1000);
                assert!(p.len() == 3 && p.iter().all(|p| p.ended == Ended::Unfinished));
            }
            t.stop(Ended::Away, at(1000));
            let (p, d) = t.take(at(5000), 1000);
            let real: Vec<_> = p.iter().filter(|p| p.stop > p.start).map(|p| (p.start, p.stop, p.ended)).collect();
            assert_eq!(real, [(0, 1000, Ended::Away)]);
            assert_eq!(p.len(), if look { 3 } else { 1 }, "rows that exist are told that they are empty");
            assert_eq!((d.len(), d[0].stop), (1, 1000));
            assert_eq!(t.take(at(6000), 1000), (vec![], vec![]));
        }
    }

    #[test]
    fn a_period_is_final_once_the_user_did_something_after_it() {
        let mut t = Tracker::new();
        t.front(A, false, at(0));
        t.front(B, false, at(4000));
        assert_eq!(t.take(at(5000), 1000).0[0].ended, Ended::Unfinished);
        assert_eq!(t.take(at(6000), 1000).0.len(), 1, "only the open one again");
        let (p, _) = t.take(at(7000), 6500);
        assert_eq!((p[0].stop, p[0].ended), (4000, Ended::Switched));
        assert_eq!(t.take(at(8000), 6500).0.len(), 1);
    }
}
