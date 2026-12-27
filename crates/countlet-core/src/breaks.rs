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
    /// The user was told when it comes back, so it keeps that time.
    promised: bool,
    /// The user has just changed the times, so the whole time begins now.
    anew: bool,
}

impl Breaks {
    pub fn set(&mut self, mins: Option<u16>) {
        let each = mins.map(|m| i64::from(m) * MINUTE);
        if each != self.each {
            // At the start nothing is known yet, and earlier use counts.
            *self = Breaks { each, begun: self.begun, left: self.left, anew: self.anew || self.is_begun(), ..Default::default() };
        }
    }

    /// The whole time begins now, however long the user has been at it.
    pub fn begin_anew(&mut self) {
        self.anew = true;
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
    }

    pub fn is_begun(&self) -> bool {
        self.begun.is_some()
    }

    pub fn away(&mut self, up: i64) {
        self.left.get_or_insert(up);
    }

    fn used(&self, up: i64) -> i64 {
        self.begun.map_or(0, |t| up - t)
    }

    pub fn when(&mut self, up: i64) -> When {
        let Some(each) = self.each else { return When::Never };
        if self.anew {
            self.wait(each, up);
        }
        let used = self.used(up);
        let left = self.next.unwrap_or(each) - used;
        if left > 0 {
            return When::In(left);
        }
        let patience = if self.asked || self.promised { LITTLE_PATIENCE } else { PATIENCE };
        When::Now { used, patience }
    }

    /// It was shown. Whether anybody saw it is not known yet.
    pub fn shown(&mut self, up: i64) {
        let each = self.each.unwrap_or_default();
        self.asked = !self.asked;
        self.next = Some(self.used(up) + if self.asked { AGAIN.min(each) } else { each });
        self.promised = false;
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
        self.promised = true;
    }

    fn wait(&mut self, ms: i64, up: i64) {
        (self.next, self.asked, self.promised, self.anew) = (Some(self.used(up) + ms), false, false, false);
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
        assert_eq!(now(&mut b, 111 * MINUTE), Some(LITTLE_PATIENCE), "it keeps the time that it promised");
        b.shown(111 * MINUTE);
        assert_eq!(b.when(111 * MINUTE), When::In(AGAIN), "a new round");
    }

    #[test]
    fn earlier_use_counts_when_countlet_opens() {
        let mut b = Breaks::default();
        b.set(Some(50));
        b.seed(Some(30 * MINUTE), 0);
        b.here(0);
        assert_eq!(b.when(0), When::In(20 * MINUTE));
        assert_eq!(b.when(20 * MINUTE), When::Now { used: 50 * MINUTE, patience: PATIENCE });
    }

    #[test]
    fn a_changed_time_begins_from_that_moment() {
        let mut b = at_it(50);
        assert_eq!(b.when(40 * MINUTE), When::In(10 * MINUTE));
        // Shorter than the use so far, longer, and off and on again: never at once.
        for mins in [20, 90] {
            b.set(Some(mins));
            assert_eq!(b.when(40 * MINUTE), When::In(i64::from(mins) * MINUTE));
        }
        b.set(None);
        assert_eq!(b.when(99 * MINUTE), When::Never);
        b.set(Some(50));
        assert_eq!(b.when(100 * MINUTE), When::In(50 * MINUTE));
        // Another setting leaves it alone.
        b.set(Some(50));
        assert_eq!(b.when(120 * MINUTE), When::In(30 * MINUTE));
    }

    #[test]
    fn turned_on_by_the_user_it_does_not_come_at_once() {
        let mut b = Breaks::default();
        b.set(Some(50));
        b.begin_anew();
        b.seed(Some(70 * MINUTE), 0);
        b.here(0);
        assert_eq!(b.when(0), When::In(50 * MINUTE));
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
