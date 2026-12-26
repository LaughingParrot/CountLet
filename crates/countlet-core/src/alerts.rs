//! Everything that CountLet can tell the user, and how each of it appears and sounds.

use crate::{queue::Stay, spots::Place, tones::Tone};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::RangeInclusive,
    time::Duration,
};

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
    /// Where the countdown before a break or a pause appears, if not in the way of the alert itself.
    #[serde(default)]
    pub countdown: Option<Way>,
    /// Without it, Windows only lists the alert.
    pub pop_up: bool,
    /// While another message waits.
    #[serde(default)]
    pub least_secs: u16,
    /// While none does.
    #[serde(default)]
    pub most_secs: u16,
    /// Its sound rings for so long, whatever becomes of the message. 0 is once.
    #[serde(default = "Look::untold")]
    pub ring_secs: u16,
    /// Files of 1.2.0 and earlier have only this.
    #[serde(default, rename = "stays_secs", skip_serializing)]
    stays_before: u8,
    /// Also during do not disturb.
    pub in_quiet: bool,
}

/// So long an alert stays if the user has not said otherwise and another one waits.
const LEAST: u16 = 5;

impl Look {
    fn untold() -> u16 {
        u16::MAX
    }

    /// Windows can't show a button that runs down.
    pub fn countdown_way(&self) -> Way {
        self.countdown.filter(|w| *w != Way::Windows).unwrap_or(if self.way == Way::Windows { Way::Pill } else { self.way })
    }

    pub fn stay(&self) -> Stay {
        let [least, most] = [self.least_secs, self.most_secs].map(|s| Duration::from_secs(s.into()));
        Stay { least, most }
    }

    pub fn ring(&self) -> Option<Duration> {
        (self.ring_secs > 0).then(|| Duration::from_secs(self.ring_secs.into()))
    }

    /// The other time follows if this one passes it.
    pub fn set_least(&mut self, secs: u16) {
        self.least_secs = secs.clamp(*Self::STAYS.start(), *Self::STAYS.end());
        self.most_secs = self.most_secs.max(self.least_secs);
    }

    pub fn set_most(&mut self, secs: u16) {
        self.most_secs = secs.clamp(*Self::STAYS.start(), *Self::STAYS.end());
        self.least_secs = self.least_secs.min(self.most_secs);
    }

    /// 0 is once.
    pub fn set_ring(&mut self, secs: u16) {
        self.ring_secs = secs.min(Self::LONGEST_RING);
    }

    pub const STAYS: RangeInclusive<u16> = 2..=10 * 60;
    pub const LONGEST_RING: u16 = 5 * 60;

    /// `usual` is what a file that says nothing means, and `shown` how long TickLet shows the end of a timer.
    fn repair(&mut self, usual: Look, shown: u8) {
        if self.most_secs == 0 {
            self.most_secs = if self.stays_before > 0 { self.stays_before.into() } else { usual.most_secs };
        }
        if self.least_secs == 0 {
            self.least_secs = LEAST.min(self.most_secs);
        }
        self.stays_before = 0;
        self.set_most(self.most_secs);
        self.set_least(self.least_secs);
        if self.ring_secs == Self::untold() {
            self.ring_secs = if usual.ring_secs > 0 { shown.into() } else { 0 };
        }
        self.set_ring(self.ring_secs);
        if self.sound.as_deref() == Some(crate::settings::OWN_SOUND) && self.own.is_none() {
            self.own = Some("Your sound".into());
        }
    }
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

    /// TickLet itself shows it.
    pub fn is_of_ticklet(self) -> bool {
        matches!(self, Alert::TimeUp | Alert::Interval)
    }

    fn usual(self) -> Look {
        use {Tone::*, Way::*};
        let (way, sound, most_secs) = match self {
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
            countdown: None,
            pop_up: true,
            least_secs: LEAST.min(most_secs),
            most_secs,
            ring_secs: if self.is_of_ticklet() { 2 } else { 0 },
            stays_before: 0,
            // Both were started by the user, who waits for them.
            in_quiet: self.is_of_ticklet(),
        }
    }
}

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
    pub const KEEP: RangeInclusive<u16> = 5..=10 * 60;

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
    pub fn repair(&mut self, shown: u8) {
        self.volume = self.volume.min(100);
        self.keep_secs = self.keep_secs.clamp(*Self::KEEP.start(), *Self::KEEP.end());
        for a in Alert::ALL {
            self.of_mut(a).repair(a.usual(), shown);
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
        assert!(Alert::ALL.iter().all(|x| Look::STAYS.contains(&a.of(*x).least_secs)));
        let tags: BTreeSet<_> = Alert::ALL.into_iter().map(Alert::tag).collect();
        assert_eq!(tags.len(), Alert::ALL.len());
    }

    #[test]
    fn a_countdown_comes_where_it_can_be_seen() {
        let mut l = Alert::Limit.usual();
        assert_eq!(l.countdown_way(), Way::Banner);
        l.way = Way::Windows;
        assert_eq!(l.countdown_way(), Way::Pill);
        l.countdown = Some(Way::Windows);
        assert_eq!(l.countdown_way(), Way::Pill);
        l.countdown = Some(Way::TickLet);
        assert_eq!(l.countdown_way(), Way::TickLet);
    }

    #[test]
    fn a_file_that_lacks_something_is_filled_up() {
        let mut a: Alerts = serde_json::from_str(
            r#"{"volume":255,"looks":{"Break":{"on":true,"way":"Pill","sound":"<own>","pop_up":false,"stays_secs":9,"in_quiet":true}}}"#,
        )
        .unwrap();
        a.repair(7);
        let b = a.of(Alert::Break).clone();
        assert_eq!((a.volume, b.way, b.own.as_deref()), (100, Way::Pill, Some("Your sound")));
        assert_eq!((b.least_secs, b.most_secs, b.ring_secs), (5, 9, 0), "as long as it stayed before");
        assert_eq!(a.of(Alert::Limit), Alerts::default().of(Alert::Limit));
        // The timer rang for as long as TickLet showed it.
        let old = r#"{"looks":{"TimeUp":{"on":true,"way":"TickLet","sound":null,"pop_up":true,"stays_secs":3,"in_quiet":true}}}"#;
        let mut a: Alerts = serde_json::from_str(old).unwrap();
        a.repair(7);
        let t = a.of(Alert::TimeUp).clone();
        assert_eq!((t.least_secs, t.most_secs, t.ring_secs), (3, 3, 7));
        // It is written in the new way, and stays as it is.
        let text = serde_json::to_string(&a).unwrap();
        assert!(!text.contains("stays_secs"));
        let mut again: Alerts = serde_json::from_str(&text).unwrap();
        again.repair(1);
        assert_eq!(again, a);
    }

    #[test]
    fn the_shortest_time_never_passes_the_longest() {
        let mut l = Alert::Break.usual();
        l.set_least(40);
        assert_eq!((l.least_secs, l.most_secs), (40, 40));
        l.set_most(10);
        assert_eq!((l.least_secs, l.most_secs), (10, 10));
        l.set_least(0);
        l.set_most(9999);
        assert_eq!((l.least_secs, l.most_secs), (2, 600));
        l.set_ring(9999);
        assert_eq!(l.ring(), Some(Duration::from_secs(300)));
        l.set_ring(0);
        assert_eq!(l.ring(), None);
    }

    #[test]
    fn there_is_always_a_way() {
        let can = |ticklet, windows| Can { ticklet, windows };
        assert_eq!(Way::ALL.map(|w| way_now(w, can(true, true))), Way::ALL);
        assert_eq!(Way::ALL.map(|w| way_now(w, can(false, false))), [Way::Pill, Way::Pill, Way::Banner, Way::Banner]);
    }
}
