//! The last nights, worked out from the usage data each time they are looked at.

use super::store::{Fault, Rows, Store};
use crate::win::clock;
use countlet_core::nights::{Night, NightReport, Schedule};

pub const NIGHTS: usize = 7;

/// Such as 20261223.
pub fn date_number(day: i64) -> i64 {
    clock::local(day).map_or(0, |t| i64::from(t.wYear) * 10_000 + i64::from(t.wMonth) * 100 + i64::from(t.wDay))
}

/// The last ones that are over, the oldest first.
pub fn last_nights(store: &Store, plan: &Schedule) -> Result<Vec<NightReport>, Fault> {
    let (now, mut day) = (clock::utc(), clock::day_start());
    let mut nights = Vec::new();
    while nights.len() < NIGHTS {
        let n = Night::new(day, clock::day_after(day), plan);
        if n.is_over(now) {
            nights.push(n);
        }
        day = clock::day_before(day);
    }
    nights.reverse();
    report(store, &nights)
}

pub fn report(store: &Store, nights: &[Night]) -> Result<Vec<NightReport>, Fault> {
    let (Some(first), Some(last)) = (nights.first(), nights.last()) else { return Ok(Vec::new()) };
    let rows = store.read(first.window().0, last.window().1)?;
    let corrected = store.nights()?;
    let one = |n: &Night| {
        let e = n.estimate(&used(&rows, n), clock::utc());
        let own = corrected.get(&date_number(n.day)).copied();
        NightReport { night: *n, sleep: own.or(e.sleep), used: e.used, corrected: own.is_some() }
    };
    Ok(nights.iter().map(one).collect())
}

/// When the computer was used around a night, whatever the app.
fn used(rows: &Rows, n: &Night) -> Vec<(i64, i64)> {
    let (from, to) = n.window();
    rows.spans.iter().filter(|s| s.stop > from && s.start < to).map(|s| (s.start, s.stop)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usage::store::RunInfo;
    use countlet_core::usage::{Ended, Period};

    #[test]
    fn nights_from_the_database() {
        const H: i64 = 3_600_000;
        let dir = std::env::temp_dir().join(format!("countlet-nights-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut store = Store::open(&dir.join("usage.db")).unwrap();
        let plan = Schedule { bed: 1410, wake: 420 };
        let today = clock::day_start();
        let day = clock::day_before(clock::day_before(clock::day_before(today)));
        let next = clock::day_after(day);
        let run = RunInfo { id: 1, exe: "a.exe".into(), name: "a".into(), opened: 0, closed: None };
        let period = |key, start, stop, run| Period { key, start, stop, run, ended: Ended::Switched };
        // The second belongs to an app that is excluded. It still shows that someone was there.
        store.write(&[run], &[period(1, day + 20 * H, next + H, Some(1)), period(2, next + 8 * H, next + 9 * H, None)], &[], &[]).unwrap();
        let all = last_nights(&store, &plan).unwrap();
        assert_eq!(all.len(), NIGHTS);
        let night = all.iter().find(|n| n.night.day == day).unwrap();
        assert_eq!((night.sleep, night.used_ms(), night.corrected), (Some((next + H, next + 8 * H)), H + H / 2, false));
        assert_eq!(all.iter().filter(|n| n.sleep.is_some()).count(), 1);

        let own = (next + 2 * H, next + 7 * H);
        store.correct_night(date_number(day), Some(own)).unwrap();
        store.correct_night(date_number(day), Some(own)).unwrap();
        let of = |s: &Store| last_nights(s, &plan).unwrap().into_iter().find(|n| n.night.day == day).unwrap();
        assert_eq!((of(&store).sleep, of(&store).corrected), (Some(own), true));
        store.correct_night(date_number(day), None).unwrap();
        assert!(!of(&store).corrected);
        store.correct_night(date_number(day), Some(own)).unwrap();
        store.forget_nights().unwrap();
        assert!(store.nights().unwrap().is_empty());
        store.correct_night(date_number(day), Some(own)).unwrap();
        store.forget_older(clock::utc()).unwrap();
        assert!(store.nights().unwrap().is_empty(), "they follow the time for which data is kept");
        drop(store);
        std::fs::remove_dir_all(dir).ok();
    }
}
