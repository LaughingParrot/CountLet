//! Turns seconds into the short text on the pill.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeText {
    pub digits: String,
    pub unit: &'static str,
}

pub fn time_text(secs: u64) -> TimeText {
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    let (digits, unit) = if h > 0 {
        (format!("{h}:{m:02}:{s:02}"), "")
    } else if m > 0 {
        (format!("{m}:{s:02}"), "")
    } else {
        (s.to_string(), "sec")
    };
    TimeText { digits, unit }
}

/// Always with minutes, such as "0:07", for a time that counts down in one place.
pub fn plain(secs: u64) -> String {
    if secs >= 60 { time_text(secs).digits } else { format!("0:{secs:02}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_countdown_keeps_its_minutes() {
        for (secs, text) in [(0, "0:00"), (7, "0:07"), (59, "0:59"), (60, "1:00"), (121, "2:01"), (3600, "1:00:00")] {
            assert_eq!(plain(secs), text);
        }
    }

    #[test]
    fn shows_only_what_is_needed() {
        for (secs, digits, unit) in [
            (3765, "1:02:45", ""),
            (3600, "1:00:00", ""),
            (3599, "59:59", ""),
            (1458, "24:18", ""),
            (545, "9:05", ""),
            (60, "1:00", ""),
            (59, "59", "sec"),
            (7, "7", "sec"),
            (0, "0", "sec"),
            (359_999, "99:59:59", ""),
            (360_000, "100:00:00", ""),
        ] {
            let t = time_text(secs);
            assert_eq!((t.digits.as_str(), t.unit), (digits, unit), "{secs}");
        }
    }
}
