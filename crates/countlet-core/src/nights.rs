//! Estimates nights from when the computer was not used.

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
/// So long before bedtime and after the wake time a night can begin and end.
const BEFORE: i64 = 3 * HOUR;
const AFTER: i64 = 4 * HOUR;
/// Shorter pauses belong to the use around them.
const PAUSE: i64 = 5 * MINUTE;
/// Shorter use, such as a look at the time, does not end the night.
const MOMENT: i64 = 2 * MINUTE;
/// A shorter time without use is no night.
const LEAST: i64 = 3 * HOUR;
/// So much use in the sleep time counts for a night.
const LATE: i64 = 5 * MINUTE;
const LONGEST: i64 = 16 * HOUR;
const NOON: u16 = 12 * 60;

/// Bedtime and wake time in minutes since midnight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Schedule {
    pub bed: u16,
    pub wake: u16,
}

impl Schedule {
    /// In minutes.
    pub fn length(self) -> u16 {
        (self.wake + 24 * 60 - self.bed) % (24 * 60)
    }
}

/// The planned night that begins in the evening of a day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Night {
    /// The midnight before the evening, and the one after it.
    pub day: i64,
    pub next: i64,
    pub bed: i64,
    pub wake: i64,
}

fn at(day: i64, minute: u16) -> i64 {
    day + i64::from(minute) * MINUTE
}

impl Night {
    pub fn new(day: i64, next: i64, s: &Schedule) -> Night {
        // Who goes to bed after midnight still calls it the night of the day before.
        let bed = at(if s.bed < NOON { next } else { day }, s.bed);
        Night { day, next, bed, wake: Night::after(day, next, bed, s.wake) }
    }

    /// The first time that the clock shows this minute after `start`.
    fn after(day: i64, next: i64, start: i64, minute: u16) -> i64 {
        [day, next, next + 24 * HOUR].map(|d| at(d, minute)).into_iter().find(|t| *t > start).unwrap_or(start)
    }

    pub fn is_over(&self, now: i64) -> bool {
        now >= self.wake
    }

    /// The times when the night can begin and end.
    pub fn window(&self) -> (i64, i64) {
        (self.bed - BEFORE, self.wake + AFTER)
    }

    /// `used` is when the computer was used, in order.
    pub fn estimate(&self, used: &[(i64, i64)], now: i64) -> Estimate {
        let mut all: Vec<(i64, i64)> = Vec::new();
        for (a, b) in used.iter().copied().filter(|(a, b)| b > a) {
            match all.last_mut() {
                Some(last) if a - last.1 < PAUSE => last.1 = last.1.max(b),
                _ => all.push((a, b)),
            }
        }
        all.retain(|(a, b)| b - a >= MOMENT);
        let (from, to) = (self.window().0, self.window().1.min(now));
        // Without use on both sides, nobody knows when the night began or ended.
        let gaps = all.windows(2).map(|w| (w[0].1, w[1].0)).filter(|(a, b)| *a > from && *b < to && b - a >= LEAST);
        let sleep = gaps.max_by_key(|(a, b)| (b - a, -a));
        let part = |(a, b): &(i64, i64)| Some((*a.max(&self.bed), *b.min(&self.wake))).filter(|(a, b)| b > a);
        Estimate { sleep, used: all.iter().filter_map(part).collect() }
    }

    /// The times that the user means by these minutes of the clock, in this night.
    pub fn at(&self, from: u16, to: u16) -> Option<(i64, i64)> {
        let start = [self.day, self.next].map(|d| at(d, from)).into_iter().min_by_key(|t| (t - self.bed).abs())?;
        let stop = Night::after(self.day, self.next, start, to);
        (stop > start && stop - start <= LONGEST).then_some((start, stop))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Estimate {
    pub sleep: Option<(i64, i64)>,
    /// Use during the planned sleep time.
    pub used: Vec<(i64, i64)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NightReport {
    pub night: Night,
    pub sleep: Option<(i64, i64)>,
    pub used: Vec<(i64, i64)>,
    /// By the user.
    pub corrected: bool,
}

impl NightReport {
    pub fn used_ms(&self) -> i64 {
        self.used.iter().map(|(a, b)| b - a).sum()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Summary {
    pub average: Option<i64>,
    /// Between the earliest and the latest bedtime.
    pub difference: Option<i64>,
    /// Nights with use during sleep time.
    pub late: usize,
}

impl Summary {
    pub fn new(all: &[NightReport]) -> Summary {
        let known: Vec<_> = all.iter().filter_map(|n| n.sleep.map(|(a, b)| (a - n.night.bed, b - a))).collect();
        let count = known.len() as i64;
        let beds = || known.iter().map(|(bed, _)| *bed);
        Summary {
            average: (count > 0).then(|| known.iter().map(|(_, ms)| ms).sum::<i64>() / count),
            difference: (count > 1).then(|| beds().max().unwrap_or(0) - beds().min().unwrap_or(0)),
            late: all.iter().filter(|n| n.used_ms() >= LATE).count(),
        }
    }
}

#[cfg(test)]
#[path = "nights_tests.rs"]
mod tests;
