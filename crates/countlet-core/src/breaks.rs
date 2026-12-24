//! When the break reminder is due. It comes after the set time at the computer. If it is ignored, it comes once more
//! soon, and then after the set time again.

const SECOND: i64 = 1000;
const MINUTE: i64 = 60 * SECOND;
/// So long away from the computer is a break.
pub const REST: i64 = 5 * MINUTE;
/// The second one of a round, after the first was ignored.
const AGAIN: i64 = 90 * SECOND;
/// How long to look for a good moment. The second one comes less than two minutes after the first.
const PATIENCE: i64 = 3 * MINUTE;
const LITTLE_PATIENCE: i64 = 20 * SECOND;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    Never,
    /// In so many milliseconds.
    In(i64),
    /// After so much use without a break. It may wait for a good moment for so long.
    Now { used: i64, patience: i64 },
}

#[derive(Debug, Default)]
pub struct Breaks {
    /// Milliseconds, or nothing while the reminder is off.
    each: Option<i64>,
    /// The start of the time without a break.
    begun: Option<i64>,
    /// When the user was last there, while they are away.
    left: Option<i64>,
    /// The use at which the next one is due, if it is not simply the set time.
    next: Option<i64>,
    /// The first one of a round was shown, and nobody answered yet.
    asked: bool,
    /// The user has just chosen this time, and wants to hear at once if it is over already.
    chosen: bool,
}

impl Breaks {
    pub fn set(&mut self, mins: Option<u16>) {
        let each = mins.map(|m| i64::from(m) * MINUTE);
        if each != self.each {
            (self.each, self.next, self.asked, self.chosen) = (each, None, false, true);
        }
    }

    /// How long the user has been at it already, if that is known.
    pub fn seed(&mut self, stretch: Option<i64>, up: i64) {
        if self.begun.is_none() {
            self.begun = stretch.map(|ms| up - ms);
        }
    }

    pub fn here(&mut self, up: i64) {
        if self.left.take().is_some_and(|t| up - t >= REST) {
            *self = Breaks { each: self.each, ..Default::default() };
        }
        self.begun.get_or_insert(up);
        // It was not over yet when it was chosen, so it comes like any other.
        self.chosen &= self.each.is_some_and(|each| self.used(up) >= each);
    }

    pub fn away(&mut self, up: i64) {
        self.left.get_or_insert(up);
    }

    fn used(&self, up: i64) -> i64 {
        self.begun.map_or(0, |t| up - t)
    }

    pub fn when(&mut self, up: i64) -> When {
        let Some(each) = self.each else { return When::Never };
        let used = self.used(up);
        let left = self.next.unwrap_or(each) - used;
        if left > 0 {
            self.chosen = false;
            return When::In(left);
        }
        let patience = if self.chosen {
            0
        } else if self.asked {
            LITTLE_PATIENCE
        } else {
            PATIENCE
        };
        When::Now { used, patience }
    }

    /// It was shown. Whether anybody saw it is not known yet.
    pub fn shown(&mut self, up: i64) {
        let each = self.each.unwrap_or_default();
        self.asked = !self.asked;
        self.next = Some(self.used(up) + if self.asked { AGAIN.min(each) } else { each });
        self.chosen = false;
    }

    /// The user has seen it, so it does not come again before the set time.
    pub fn seen(&mut self, up: i64) {
        self.wait(self.each.unwrap_or_default(), up);
    }

    /// A whole break was taken, although the computer was not left.
    pub fn taken(&mut self, up: i64) {
        *self = Breaks { each: self.each, begun: Some(up), ..Default::default() };
    }

    pub fn later(&mut self, mins: u8, up: i64) {
        self.wait(i64::from(mins) * MINUTE, up);
    }

    fn wait(&mut self, ms: i64, up: i64) {
        (self.next, self.asked, self.chosen) = (Some(self.used(up) + ms), false, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at_it(mins: u16) -> Breaks {
        let mut b = Breaks::default();
        b.set(Some(mins));
        b.here(0);
        b
    }

    fn now(b: &mut Breaks, up: i64) -> Option<i64> {
        match b.when(up) {
            When::Now { patience, .. } => Some(patience),
            _ => None,
        }
    }

    #[test]
    fn ignored_it_comes_twice_in_each_round() {
        let mut b = at_it(50);
        assert_eq!(b.when(0), When::In(50 * MINUTE));
        let mut up = 50 * MINUTE;
        for _ in 0..3 {
            assert_eq!(b.when(up), When::Now { used: up, patience: PATIENCE });
            b.shown(up);
            assert_eq!(b.when(up), When::In(90 * SECOND));
            up += 90 * SECOND;
            assert_eq!(now(&mut b, up), Some(LITTLE_PATIENCE));
            b.shown(up);
            assert_eq!(b.when(up), When::In(50 * MINUTE), "the whole time again");
            up += 50 * MINUTE;
        }
        const { assert!(AGAIN + LITTLE_PATIENCE < 2 * MINUTE) };
    }

    #[test]
    fn an_answer_ends_the_round() {
        let mut b = at_it(50);
        b.when(50 * MINUTE);
        b.shown(50 * MINUTE);
        b.seen(51 * MINUTE);
        assert_eq!(b.when(51 * MINUTE), When::In(50 * MINUTE));
        b.shown(101 * MINUTE);
        b.later(10, 101 * MINUTE);
        assert_eq!(b.when(101 * MINUTE), When::In(10 * MINUTE));
        b.shown(111 * MINUTE);
        assert_eq!(b.when(111 * MINUTE), When::In(AGAIN), "a new round");
    }

    #[test]
    fn earlier_use_counts_and_is_said_at_once() {
        let mut b = Breaks::default();
        b.seed(Some(70 * MINUTE), 0);
        b.here(0);
        assert_eq!(b.when(0), When::Never);
        b.set(Some(50));
        assert_eq!(b.when(0), When::Now { used: 70 * MINUTE, patience: 0 });
        b.shown(0);
        // A shorter time that is over too is said at once again, a longer one waits.
        b.set(Some(20));
        assert_eq!(now(&mut b, MINUTE), Some(0));
        b.set(Some(90));
        assert_eq!(b.when(MINUTE), When::In(19 * MINUTE));
        assert_eq!(now(&mut b, 20 * MINUTE), Some(PATIENCE), "that was not just now");
        b.set(None);
        assert_eq!(b.when(99 * MINUTE), When::Never);
    }

    #[test]
    fn five_minutes_away_start_it_over() {
        let mut b = at_it(50);
        b.away(10 * MINUTE);
        b.away(12 * MINUTE);
        b.here(14 * MINUTE);
        assert_eq!(b.when(14 * MINUTE), When::In(36 * MINUTE), "four minutes are no break");
        b.shown(50 * MINUTE);
        b.away(51 * MINUTE);
        b.here(56 * MINUTE);
        assert_eq!(b.when(56 * MINUTE), When::In(50 * MINUTE));
    }

    #[test]
    fn a_break_that_was_taken_starts_it_over() {
        let mut b = at_it(50);
        b.shown(50 * MINUTE);
        b.taken(56 * MINUTE);
        assert_eq!(b.when(56 * MINUTE), When::In(50 * MINUTE));
        assert_eq!(now(&mut b, 106 * MINUTE), Some(PATIENCE), "and it is the first of a new round");
    }

    #[test]
    fn a_very_short_time() {
        let mut b = at_it(1);
        b.shown(MINUTE);
        assert_eq!(b.when(MINUTE), When::In(MINUTE), "the second one is not later than the next round");
    }
}
