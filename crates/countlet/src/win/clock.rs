use countlet_core::status::clock_text;
use std::time::Duration;
use windows::Win32::{
    Foundation::{FILETIME, SYSTEMTIME},
    System::{
        SystemInformation::{GetLocalTime, GetTickCount},
        Time::{
            FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime, TzSpecificLocalTimeToSystemTime,
        },
        WindowsProgramming::{QueryInterruptTime, QueryInterruptTimePrecise, QueryUnbiasedInterruptTime},
    },
    UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
};

/// Time since Windows started, including sleep. Changing the date or time zone does not affect it.
pub fn now() -> Duration {
    pretend!(|d| d.now());
    Duration::from_nanos(unsafe { QueryInterruptTime() } * 100)
}

/// Like `now`, but good enough for the next picture of a movement. `now` may stand still for 16 ms.
pub fn precise() -> Duration {
    pretend!(|d| d.now());
    Duration::from_nanos(unsafe { QueryInterruptTimePrecise() } * 100)
}

/// The date and time on the wall.
fn wall() -> SYSTEMTIME {
    pretend!(|d| local(d.utc()).unwrap_or_default());
    unsafe { GetLocalTime() }
}

/// The clock on the wall, in seconds since midnight.
pub fn secs_of_day() -> u32 {
    let t = wall();
    u32::from(t.wHour) * 3600 + u32::from(t.wMinute) * 60 + u32::from(t.wSecond)
}

/// Like `now`, but it stands still while the computer sleeps.
pub fn awake() -> Duration {
    pretend!(|d| d.awake.get());
    let mut ticks = 0;
    // It can only fail for an unusable address.
    let _ = unsafe { QueryUnbiasedInterruptTime(&mut ticks) };
    Duration::from_nanos(ticks * 100)
}

/// From 1601 to 1970, in milliseconds.
const EPOCH: i64 = 11_644_473_600_000;

/// UTC in milliseconds since 1970.
pub fn utc() -> i64 {
    pretend!(|d| d.utc());
    std::time::UNIX_EPOCH.elapsed().map_or(0, |t| t.as_millis() as i64)
}

/// The last midnight here, as `utc` gives it.
pub fn day_start() -> i64 {
    midnight_of(wall())
}

const HOUR: i64 = 3_600_000;

/// The next midnight here. Not simply a day later, because of summer time.
pub fn next_day() -> i64 {
    let middle = day_start() + 36 * HOUR;
    local(middle).map_or(middle - 12 * HOUR, midnight_of)
}

/// The midnight after a midnight.
pub fn day_after(day: i64) -> i64 {
    local(day + 36 * HOUR).map_or(day + 24 * HOUR, midnight_of)
}

/// The midnight at which a day begins here.
pub fn midnight(year: u16, month: u16, day: u16) -> Option<i64> {
    let t = SYSTEMTIME { wYear: year, wMonth: month, wDay: day, ..Default::default() };
    let ms = midnight_of(t);
    local(ms).filter(|l| (l.wYear, l.wMonth, l.wDay) == (year, month, day)).map(|_| ms)
}

/// The midnight before a midnight.
pub fn day_before(day: i64) -> i64 {
    local(day - 12 * HOUR).map_or(day - 24 * HOUR, midnight_of)
}

/// A time of `utc` as the clock here shows it.
pub fn local(ms: i64) -> Option<SYSTEMTIME> {
    let ticks = ms.checked_add(EPOCH)?.checked_mul(10_000)?;
    let file = FILETIME { dwHighDateTime: (ticks >> 32) as u32, dwLowDateTime: ticks as u32 };
    let (mut world, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        FileTimeToSystemTime(&file, &mut world).ok()?;
        SystemTimeToTzSpecificLocalTime(None, &world, &mut local).ok()?;
    }
    Some(local)
}

/// "9:05 AM".
pub fn text_at(ms: i64) -> String {
    local(ms).map_or(String::new(), |t| clock_text(u64::from(t.wHour) * 3600 + u64::from(t.wMinute) * 60))
}

fn midnight_of(today: SYSTEMTIME) -> i64 {
    let midnight = SYSTEMTIME { wHour: 0, wMinute: 0, wSecond: 0, wMilliseconds: 0, ..today };
    let (mut world, mut file) = (SYSTEMTIME::default(), FILETIME::default());
    let known = unsafe {
        TzSpecificLocalTimeToSystemTime(None, &midnight, &mut world)
            .and_then(|()| SystemTimeToFileTime(&world, &mut file))
    };
    match known {
        Ok(()) => (i64::from(file.dwHighDateTime) << 32 | i64::from(file.dwLowDateTime)) / 10_000 - EPOCH,
        Err(_) => utc() - i64::from(secs_of_day()) * 1000,
    }
}

/// How long ago the mouse or keyboard was last used.
pub fn since_input() -> Duration {
    pretend!(|d| d.idle.get());
    let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    if !unsafe { GetLastInputInfo(&mut last) }.as_bool() {
        return Duration::ZERO;
    }
    // This counter starts again after 49 days. Input can also come between the two calls.
    let ms = unsafe { GetTickCount() }.wrapping_sub(last.dwTime);
    Duration::from_millis(if ms > u32::MAX / 2 { 0 } else { ms.into() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn midnight_is_as_long_ago_as_the_clock_says() {
        let ago = (utc() - day_start()) / 1000;
        // Twice a year a day has 23 or 25 hours.
        let off = (ago - i64::from(secs_of_day())).abs();
        assert!(off <= 1 || (3599..=3601).contains(&off), "{ago}");
        let day = (next_day() - day_start()) / 3_600_000;
        assert!((23..=25).contains(&day) && next_day() > utc(), "{day}");
        assert!((23..=25).contains(&((day_start() - day_before(day_start())) / HOUR)));
        assert_eq!(day_after(day_start()), next_day());
        assert_eq!(midnight(2026, 2, 30), None);
        let new_year = midnight(2027, 1, 1).unwrap();
        assert_eq!(day_after(midnight(2026, 12, 31).unwrap()), new_year);
        let t = local(day_start()).unwrap();
        assert_eq!((t.wHour, t.wMinute), (0, 0));
        assert!(local(i64::MAX).is_none() && local(i64::MIN).is_none());
        assert!(awake() <= now() && since_input() < now());
    }

    #[test]
    fn keeps_real_time() {
        let (start, check) = (now(), std::time::Instant::now());
        std::thread::sleep(Duration::from_millis(300));
        let (passed, real) = (now() - start, check.elapsed());
        assert!(passed.abs_diff(real) < Duration::from_millis(40), "{passed:?} instead of {real:?}");
        assert!(secs_of_day() < 24 * 3600);
    }
}
