use std::time::Duration;
use windows::Win32::{
    Foundation::{FILETIME, SYSTEMTIME},
    System::{
        SystemInformation::{GetLocalTime, GetTickCount},
        Time::{
            FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime, TzSpecificLocalTimeToSystemTime,
        },
        WindowsProgramming::{QueryInterruptTime, QueryUnbiasedInterruptTime},
    },
    UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
};

/// Time since Windows started, including sleep. Changing the date or time zone does not affect it.
pub fn now() -> Duration {
    Duration::from_nanos(unsafe { QueryInterruptTime() } * 100)
}

/// The clock on the wall, in seconds since midnight.
pub fn secs_of_day() -> u32 {
    let t = unsafe { GetLocalTime() };
    u32::from(t.wHour) * 3600 + u32::from(t.wMinute) * 60 + u32::from(t.wSecond)
}

/// Like `now`, but it stands still while the computer sleeps.
pub fn awake() -> Duration {
    let mut ticks = 0;
    // It can only fail for an unusable address.
    let _ = unsafe { QueryUnbiasedInterruptTime(&mut ticks) };
    Duration::from_nanos(ticks * 100)
}

/// From 1601 to 1970, in milliseconds.
const EPOCH: i64 = 11_644_473_600_000;

/// UTC in milliseconds since 1970.
pub fn utc() -> i64 {
    std::time::UNIX_EPOCH.elapsed().map_or(0, |t| t.as_millis() as i64)
}

/// The last midnight here, as `utc` gives it.
pub fn day_start() -> i64 {
    midnight_of(unsafe { GetLocalTime() })
}

/// The next midnight here. Not simply a day later, because of summer time.
pub fn next_day() -> i64 {
    let middle = (day_start() + 36 * 3_600_000 + EPOCH) * 10_000;
    let file = FILETIME { dwHighDateTime: (middle >> 32) as u32, dwLowDateTime: middle as u32 };
    let (mut world, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    let known = unsafe {
        FileTimeToSystemTime(&file, &mut world).and_then(|()| SystemTimeToTzSpecificLocalTime(None, &world, &mut local))
    };
    known.map_or(day_start() + 24 * 3_600_000, |()| midnight_of(local))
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
