//! The time in which the user can still say no.

use std::time::Duration;

/// A longer gap between two looks means that the computer has slept.
const ASLEEP: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Countdown {
    pub end: Duration,
    pub long: Duration,
}

impl Countdown {
    pub fn new(now: Duration, long: Duration) -> Self {
        Countdown { end: now + long, long }
    }

    pub fn left(&self, now: Duration) -> Duration {
        self.end.saturating_sub(now)
    }

    pub fn is_over(&self, now: Duration) -> bool {
        now >= self.end
    }

    /// From 1 to 0. In whole seconds for those who want no movement.
    pub fn part(&self, now: Duration, still: bool) -> f32 {
        if self.long.is_zero() {
            return 0.0;
        }
        let left = if still { Duration::from_secs(self.secs(now)) } else { self.left(now) };
        (left.as_secs_f32() / self.long.as_secs_f32()).min(1.0)
    }

    /// The seconds that the user reads. The last one is 1.
    fn secs(&self, now: Duration) -> u64 {
        self.left(now).as_millis().div_ceil(1000) as u64
    }

    /// "0:20".
    pub fn text(&self, now: Duration) -> String {
        let secs = self.secs(now);
        format!("{}:{:02}", secs / 60, secs % 60)
    }

    /// The same beginning with another length.
    pub fn of_length(&self, long: Duration) -> Self {
        Countdown { end: (self.end + long).saturating_sub(self.long), long }
    }

    /// Nothing may begin while nobody could see it coming.
    pub fn has_slept(last: Duration, now: Duration) -> bool {
        now.saturating_sub(last) > ASLEEP
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: fn(u64) -> Duration = Duration::from_secs;

    #[test]
    fn it_runs_out_exactly_at_its_end() {
        let c = Countdown::new(S(100), S(80));
        assert_eq!((c.text(S(100)), c.part(S(100), false)), ("1:20".into(), 1.0));
        assert_eq!((c.text(S(140)), c.part(S(140), false)), ("0:40".into(), 0.5));
        let last = S(180) - Duration::from_millis(10);
        assert_eq!((c.text(last), c.is_over(last)), ("0:01".into(), false));
        assert_eq!((c.text(S(180)), c.part(S(180), false), c.is_over(S(180))), ("0:00".into(), 0.0, true));
        assert_eq!(c.part(S(900), true), 0.0);
    }

    #[test]
    fn without_movement_it_goes_in_seconds() {
        let c = Countdown::new(S(0), S(10));
        let at = |ms| c.part(Duration::from_millis(ms), true);
        assert_eq!([at(0), at(1), at(999), at(1000), at(9999)], [1.0, 1.0, 1.0, 0.9, 0.1]);
    }

    #[test]
    fn another_length_counts_at_once() {
        let c = Countdown::new(S(10), S(20)).of_length(S(60));
        assert_eq!(c, Countdown::new(S(10), S(60)));
        assert!(c.of_length(S(5)).is_over(S(15)));
    }

    #[test]
    fn sleep_stops_it() {
        assert!(!Countdown::has_slept(S(1), S(2)) && Countdown::has_slept(S(1), S(60)));
    }
}
