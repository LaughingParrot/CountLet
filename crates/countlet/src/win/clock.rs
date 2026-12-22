use std::time::Duration;
use windows::Win32::System::{SystemInformation::GetLocalTime, WindowsProgramming::QueryInterruptTime};

/// Time since Windows started, including sleep. Changing the date or time zone does not affect it.
pub fn now() -> Duration {
    Duration::from_nanos(unsafe { QueryInterruptTime() } * 100)
}

/// The clock on the wall, in seconds since midnight.
pub fn secs_of_day() -> u32 {
    let t = unsafe { GetLocalTime() };
    u32::from(t.wHour) * 3600 + u32::from(t.wMinute) * 60 + u32::from(t.wSecond)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_real_time() {
        let (start, check) = (now(), std::time::Instant::now());
        std::thread::sleep(Duration::from_millis(300));
        let (passed, real) = (now() - start, check.elapsed());
        assert!(passed.abs_diff(real) < Duration::from_millis(40), "{passed:?} instead of {real:?}");
        assert!(secs_of_day() < 24 * 3600);
    }
}
