//! The day in two short lines, for whoever points at the tray icon.

use crate::report::length;

pub const MOTTO: &str = "Count what matters";
const MINUTE: i64 = 60_000;
/// Bedtime is no news before that.
const EVENING: i64 = 120 * MINUTE;

/// What may come next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Coming {
    TimerEnd,
    FocusEnd,
    Break,
    Bedtime,
}

impl Coming {
    fn text(self, ms: i64) -> String {
        let what = match self {
            Coming::TimerEnd => "timer ends",
            Coming::FocusEnd => "target ends",
            Coming::Break => "break",
            Coming::Bedtime => "bedtime",
        };
        // Whole minutes, of which the last one is not zero.
        format!("Next: {what} in {}", length((ms + MINUTE - 1) / MINUTE * MINUTE))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Glance {
    /// "until restart", if CountLet is frozen.
    pub frozen: Option<String>,
    /// Do not disturb is on for the whole computer.
    pub quiet: bool,
    /// "Tracking off", if it is.
    pub tracking: String,
    /// The time in all apps today, if it is known.
    pub today: Option<i64>,
    /// What lies ahead, in so many milliseconds each.
    pub coming: Vec<(Coming, i64)>,
}

impl Glance {
    /// Never a name of an app or a website, because anybody may look at the screen.
    pub fn text(&self) -> String {
        if let Some(until) = &self.frozen {
            return format!("Frozen {until}");
        }
        let off = !self.tracking.is_empty();
        let day = match self.today {
            _ if off && self.quiet => Some(format!("Do not disturb\n{}", self.tracking)),
            _ if off => Some(self.tracking.clone()),
            Some(ms) if ms < MINUTE => Some("Under a minute today".into()),
            Some(ms) => Some(format!("{} today", length(ms))),
            None => None,
        };
        // Without tracking, nothing but the timer comes.
        let matters = |(what, ms): &&(Coming, i64)| {
            *ms > 0 && (*what == Coming::TimerEnd || !off) && (*what != Coming::Bedtime || *ms <= EVENING)
        };
        let next = self.coming.iter().filter(matters).min_by_key(|(_, ms)| *ms).map(|(what, ms)| what.text(*ms));
        let lines: Vec<_> = day.into_iter().chain(next).collect();
        if lines.is_empty() { MOTTO.into() } else { lines.join("\n") }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_day_in_two_lines() {
        let g = Glance { today: Some(200 * MINUTE), ..Default::default() };
        assert_eq!(g.text(), "3 h 20 min today");
        let next = |coming: &[(Coming, i64)]| Glance { coming: coming.to_vec(), ..g.clone() }.text();
        assert_eq!(next(&[(Coming::Break, 40 * MINUTE), (Coming::TimerEnd, 11 * MINUTE + 1)]), "3 h 20 min today\nNext: timer ends in 12 min");
        assert_eq!(next(&[(Coming::FocusEnd, 1)]), "3 h 20 min today\nNext: target ends in 1 min");
        assert_eq!(next(&[(Coming::Bedtime, 121 * MINUTE)]), "3 h 20 min today", "that is far away");
        assert_eq!(next(&[(Coming::Bedtime, 90 * MINUTE), (Coming::Break, -5)]), "3 h 20 min today\nNext: bedtime in 1 h 30 min");
        assert_eq!(Glance { today: Some(5), ..Default::default() }.text(), "Under a minute today");
    }

    #[test]
    fn what_is_left_when_something_is_off() {
        let coming = vec![(Coming::TimerEnd, 5 * MINUTE)];
        let off = Glance { coming: coming.clone(), ..Default::default() };
        assert_eq!((Glance::default().text().as_str(), off.text().as_str()), (MOTTO, "Next: timer ends in 5 min"));
        let mut none = Glance { tracking: "Tracking off".into(), today: Some(MINUTE), ..off };
        assert_eq!(none.text(), "Tracking off\nNext: timer ends in 5 min");
        none.coming = vec![(Coming::Break, MINUTE), (Coming::Bedtime, MINUTE), (Coming::FocusEnd, MINUTE)];
        assert_eq!(none.text(), "Tracking off");
        none.quiet = true;
        assert_eq!(none.text(), "Do not disturb\nTracking off");
        assert_eq!(Glance { frozen: Some("until restart".into()), ..none }.text(), "Frozen until restart");
    }

    /// Windows shows no more than 127 characters.
    #[test]
    fn it_fits_into_a_tip() {
        let long = Glance { today: Some(i64::from(u32::MAX)), coming: vec![(Coming::FocusEnd, i64::from(u32::MAX))], ..Default::default() };
        assert!(long.text().len() < 127);
    }
}
