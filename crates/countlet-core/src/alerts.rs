//! Everything that CountLet can tell the user, and how each of it appears and sounds.

use crate::{spots::Place, tones::Tone};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Alert {
    /// The timer has ended.
    TimeUp,
    /// The stopwatch has reached an interval.
    Interval,
    Break,
    /// So much time was spent in one app.
    Spent,
    Limit,
    /// The user is away from what they wanted to focus on, or the focus is over.
    Focus,
    Bedtime,
    /// A crash or a component that does not work.
    Failure,
    /// The extension of a browser has stopped.
    Browser,
    /// There is a new version, or it was installed.
    Update,
}

/// Where an alert can be seen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Way {
    TickLet,
    Pill,
    Banner,
    Windows,
}

impl Way {
    pub const ALL: [Way; 4] = [Way::TickLet, Way::Pill, Way::Banner, Way::Windows];

    pub fn name(self) -> &'static str {
        match self {
            Way::TickLet => "In TickLet",
            Way::Pill => "Small pill",
            Way::Banner => "Banner",
            Way::Windows => "Windows",
        }
    }
}

/// What a message in TickLet may do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Fitting {
    /// It uses only what is free around TickLet.
    #[default]
    Space,
    /// TickLet grows where it is, also over what lies beside it.
    InPlace,
}

impl Fitting {
    pub const ALL: [Fitting; 2] = [Fitting::Space, Fitting::InPlace];

    pub fn name(self) -> &'static str {
        match self {
            Fitting::Space => "Fit the space",
            Fitting::InPlace => "Expand in place",
        }
    }
}

/// How one alert looks and sounds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Look {
    /// Only for alerts that no other page turns on, see `Settings::has_alert`.
    pub on: bool,
    pub way: Way,
    /// A sound of CountLet, a file name in the Windows sound folder, or `OWN_SOUND`. `None` is silent.
    pub sound: Option<String>,
    /// The name of the file that the user chose. Its sound is kept beside the settings file.
    #[serde(default)]
    pub own: Option<String>,
    /// Without it, Windows only lists the alert.
    pub pop_up: bool,
    pub stays_secs: u8,
    /// Also during do not disturb.
    pub in_quiet: bool,
}

impl Alert {
    pub const ALL: [Alert; 10] = [
        Alert::TimeUp,
        Alert::Interval,
        Alert::Break,
        Alert::Spent,
        Alert::Limit,
        Alert::Focus,
        Alert::Bedtime,
        Alert::Failure,
        Alert::Browser,
        Alert::Update,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Alert::TimeUp => "Time is up",
            Alert::Interval => "Interval reached",
            Alert::Break => "Break reminder",
            Alert::Spent => "Time spent in an app",
            Alert::Limit => "Time limit reached",
            Alert::Focus => "Away from target",
            Alert::Bedtime => "Bedtime",
            Alert::Failure => "Something went wrong",
            Alert::Browser => "Browser not connected",
            Alert::Update => "New version",
        }
    }

    /// The name of the note in Windows. A new one replaces the one before.
    pub fn tag(self) -> &'static str {
        match self {
            Alert::TimeUp => "time",
            Alert::Interval => "interval",
            Alert::Break => "break",
            Alert::Spent => "spent",
            Alert::Limit => "limit",
            Alert::Focus => "focus",
            Alert::Bedtime => "bedtime",
            Alert::Failure => "failure",
            Alert::Browser => "browser",
            Alert::Update => "update",
        }
    }

    fn usual(self) -> Look {
        use {Tone::*, Way::*};
        let (way, sound, stays_secs) = match self {
            Alert::TimeUp => (TickLet, Some(SoftChime), 12),
            Alert::Interval => (TickLet, Some(Tick), 3),
            Alert::Break => (Banner, Some(CalmBell), 20),
            Alert::Spent => (Pill, None, 3),
            Alert::Limit => (Banner, Some(TwoNotes), 20),
            Alert::Focus => (Banner, Some(Tone::Marimba), 20),
            Alert::Bedtime => (Windows, Some(NightBell), 20),
            Alert::Failure | Alert::Browser => (Windows, None, 20),
            Alert::Update => (Banner, None, 20),
        };
        Look {
            on: self != Alert::Browser,
            way,
            sound: sound.map(|t| t.id().into()),
            own: None,
            pop_up: true,
            stays_secs,
            // Both were started by the user, who waits for them.
            in_quiet: matches!(self, Alert::TimeUp | Alert::Interval),
        }
    }
}

/// What can be chosen for how long an alert stays, in seconds.
pub const STAYS: [u8; 7] = [3, 5, 8, 12, 20, 30, 60];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alerts {
    /// For all of them, up to 100.
    pub volume: u8,
    /// Where the small pill lies near an app.
    pub place: Place,
    pub fitting: Fitting,
    /// So long a message in TickLet can still be read and answered in its list.
    pub keep_secs: u16,
    looks: BTreeMap<Alert, Look>,
}

impl Default for Alerts {
    fn default() -> Self {
        Alerts { volume: 100, place: Place::default(), fitting: Fitting::default(), keep_secs: 30, looks: Alert::ALL.map(|a| (a, a.usual())).into() }
    }
}

impl Alerts {
    pub const KEEP: std::ops::RangeInclusive<u16> = 5..=10 * 60;

    pub fn of(&self, a: Alert) -> &Look {
        &self.looks[&a]
    }

    pub fn of_mut(&mut self, a: Alert) -> &mut Look {
        self.looks.entry(a).or_insert_with(|| a.usual())
    }

    /// Those that are told also during do not disturb.
    pub fn in_quiet(&self) -> BTreeSet<Alert> {
        self.looks.iter().filter(|(_, l)| l.in_quiet).map(|(a, _)| *a).collect()
    }

    /// A file may lack alerts that are newer than itself.
    pub fn repair(&mut self) {
        self.volume = self.volume.min(100);
        self.keep_secs = self.keep_secs.clamp(*Self::KEEP.start(), *Self::KEEP.end());
        for a in Alert::ALL {
            let l = self.of_mut(a);
            l.stays_secs = STAYS.into_iter().min_by_key(|s| s.abs_diff(l.stays_secs)).unwrap_or(l.stays_secs);
            if l.sound.as_deref() == Some(crate::settings::OWN_SOUND) && l.own.is_none() {
                l.own = Some("Your sound".into());
            }
        }
    }
}

/// What is possible at this moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Can {
    /// TickLet is in sight and has room to say something.
    pub ticklet: bool,
    /// CountLet may use the notification centre.
    pub windows: bool,
}

/// How it appears now, if what was chosen is not possible.
pub fn way_now(chosen: Way, can: Can) -> Way {
    match chosen {
        Way::TickLet if !can.ticklet => Way::Pill,
        Way::Windows if !can.windows => Way::Banner,
        way => way,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_looks() {
        let a = Alerts::default();
        let look = |x| (a.of(x).way, a.of(x).sound.as_deref());
        assert_eq!(look(Alert::TimeUp), (Way::TickLet, Some("<soft chime>")));
        assert_eq!(look(Alert::Spent), (Way::Pill, None));
        assert_eq!(look(Alert::Break), (Way::Banner, Some("<calm bell>")));
        assert_eq!(look(Alert::Bedtime), (Way::Windows, Some("<night bell>")));
        assert_eq!(a.in_quiet(), [Alert::TimeUp, Alert::Interval].into());
        let off: Vec<_> = Alert::ALL.into_iter().filter(|x| !a.of(*x).on).collect();
        assert_eq!(off, [Alert::Browser]);
        // What is chosen at first can also be chosen again.
        assert!(Alert::ALL.iter().all(|x| STAYS.contains(&a.of(*x).stays_secs)));
        let tags: BTreeSet<_> = Alert::ALL.into_iter().map(Alert::tag).collect();
        assert_eq!(tags.len(), Alert::ALL.len());
    }

    #[test]
    fn a_file_that_lacks_something_is_filled_up() {
        let mut a: Alerts = serde_json::from_str(
            r#"{"volume":255,"looks":{"Break":{"on":true,"way":"Pill","sound":"<own>","pop_up":false,"stays_secs":9,"in_quiet":true}}}"#,
        )
        .unwrap();
        a.repair();
        let b = a.of(Alert::Break).clone();
        assert_eq!((a.volume, b.way, b.stays_secs, b.own.as_deref()), (100, Way::Pill, 8, Some("Your sound")));
        assert_eq!(a.of(Alert::Limit), Alerts::default().of(Alert::Limit));
    }

    #[test]
    fn there_is_always_a_way() {
        let can = |ticklet, windows| Can { ticklet, windows };
        assert_eq!(Way::ALL.map(|w| way_now(w, can(true, true))), Way::ALL);
        assert_eq!(Way::ALL.map(|w| way_now(w, can(false, false))), [Way::Pill, Way::Pill, Way::Banner, Way::Banner]);
    }
}
