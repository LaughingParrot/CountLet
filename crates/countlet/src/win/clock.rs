use std::time::Duration;
use windows::Win32::System::WindowsProgramming::QueryInterruptTime;

/// Time since Windows started, including sleep. Changing the date or time zone does not affect it.
pub fn now() -> Duration {
    Duration::from_nanos(unsafe { QueryInterruptTime() } * 100)
}
