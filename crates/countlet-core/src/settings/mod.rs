//! The user's choices, and the file that keeps them.

use crate::log::Deed;
use crate::{ahead::Shows, alerts::{Alert, Alerts}, clicks::ClickSetup, engine::Mode, focus::FocusSettings, geometry::Anchor, hotkey::Hotkey, upgrade};
use commands::first_shortcuts;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io, path::Path, thread, time::Duration};

pub mod calls;
mod chats;
mod commands;
mod health;
mod pause;
mod places;
mod privacy;
mod ring;
mod usage;

pub(crate) use commands::second_shortcuts;
pub use chats::{ChatRow, ChatSettings};
pub use commands::{Command, Recorded};
pub use health::{HealthSettings, Limit, Quiet, SleepSettings};
pub use pause::Pause;
pub use places::{app_key, file_of, kept_for, AwaySettings, Choice, Place, SnapSettings, WhenFloating, WhenFull};
pub use privacy::{at_start, PrivacySettings};
pub use ring::{Colour, Design, Ring, Stages};
pub use usage::{AiSettings, Keep, MAX_AWAY_MINS, MAX_KEEP, Unit, UsageSettings};

/// 99:59:59
pub const MAX_DURATION_SECS: u32 = 359_999;
pub const MAX_ALERT_SECS: u8 = 30;
/// Stands for the user's own sound. No file can have this name.
pub const OWN_SOUND: &str = "<own>";
/// Farther than any screen, and small enough for safe sums.
const MAX_PLACE: i32 = 100_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shape {
    Pill,
    Disc,
}

/// How the pill looks in a title bar or in the taskbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SnappedLook {
    /// It fills like a battery.
    #[default]
    Battery,
    /// Only the time and a dot.
    Minimal,
}

/// What TickLet and its messages lie on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Ground {
    /// Near black or near white, like the theme.
    #[default]
    Theme,
    /// Red, green and blue. Up to 1.3.0 a colour was the same in both themes.
    Colour([u8; 3]),
    Pair { dark: [u8; 3], light: [u8; 3] },
}

impl Ground {
    pub const NEAR_BLACK: [u8; 3] = [0x0d, 0x0e, 0x11];
    pub const NEAR_WHITE: [u8; 3] = [0xf1, 0xf2, 0xf6];
    /// The colours that CountLet offers, for the dark and the light theme.
    pub const OFFERED: [(&'static str, [u8; 3], [u8; 3]); 6] = [
        ("Black and white", Self::NEAR_BLACK, Self::NEAR_WHITE),
        ("Graphite", [0x2b, 0x2f, 0x38], [0xd6, 0xda, 0xe2]),
        ("Navy", [0x12, 0x21, 0x3f], [0xd3, 0xe1, 0xf8]),
        ("Forest", [0x0f, 0x2b, 0x22], [0xd2, 0xee, 0xe0]),
        ("Plum", [0x2c, 0x18, 0x38], [0xea, 0xda, 0xf5]),
        ("Rose", [0x3a, 0x16, 0x22], [0xfa, 0xdc, 0xe4]),
    ];

    /// For the dark and the light theme.
    pub fn pair(self) -> ([u8; 3], [u8; 3]) {
        match self {
            Ground::Theme => (Self::NEAR_BLACK, Self::NEAR_WHITE),
            Ground::Colour(c) => (c, c),
            Ground::Pair { dark, light } => (dark, light),
        }
    }

    pub fn colour(self, dark: bool) -> [u8; 3] {
        let (in_dark, in_light) = self.pair();
        if dark { in_dark } else { in_light }
    }

    /// Which of the offered ones it is.
    pub fn offered(self) -> Option<usize> {
        Self::OFFERED.iter().position(|(_, dark, light)| self.pair() == (*dark, *light))
    }

    /// An offered colour of earlier versions now has one for each theme. The user's own stays the same in both.
    pub fn for_both_themes(self) -> Ground {
        let Ground::Colour(c) = self else { return self };
        let known = Self::OFFERED.iter().find(|(_, dark, _)| *dark == c || c == Self::NEAR_WHITE);
        known.map_or(Ground::Pair { dark: c, light: c }, |(_, dark, light)| Ground::Pair { dark: *dark, light: *light })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Theme {
    System,
    Light,
    Dark,
}

/// What the settings window still has to show by itself.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tour {
    /// To somebody new.
    #[default]
    Welcome,
    /// To somebody who knows an earlier version.
    News,
    Seen,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Diagnostics {
    /// Show a card when a component fails.
    pub notify: bool,
    /// Note what is done with CountLet as well, not only what fails.
    pub detailed: bool,
    /// The last crash that the user was asked about, and when, in UTC milliseconds.
    pub asked: Option<(String, i64)>,
}

impl Default for Diagnostics {
    fn default() -> Self {
        Diagnostics { notify: true, detailed: false, asked: None }
    }
}

/// New versions of CountLet. Without a yes from the user nothing goes online.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateSettings {
    /// Ask GitHub once a day.
    pub look: bool,
    /// Install without a question.
    pub install: bool,
    /// The user has decided about `look`.
    pub asked: bool,
    /// The last version that the user was told about.
    pub told: Option<String>,
    /// An installer for this version was started.
    pub installing: Option<String>,
    /// This version could not be installed, so it is not tried again without the user.
    pub skip: Option<String>,
}

/// Whether the user's time is counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tracks {
    On,
    /// Until then, or until the user turns it on.
    Off(Option<Pause>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Which version of the file this is, see `upgrade`. Files of 1.0.1 and earlier have none.
    #[serde(default)]
    pub version: u32,
    pub mode: Mode,
    pub duration_secs: u32,
    /// What TickLet shows while neither of them runs.
    pub shows: Shows,
    /// The stopwatch alerts, and its ring is full, each time it has run this long.
    pub stopwatch_every_secs: u32,
    /// The timer begins again by itself when time is up.
    pub restarts: bool,
    /// The mouse wheel changes the time while the mouse is on TickLet.
    pub scrolls: bool,
    pub shape: Shape,
    /// Of the floating TickLet, in percent.
    pub size: u8,
    pub snapped_look: SnappedLook,
    pub ground: Ground,
    pub ring: Ring,
    pub theme: Theme,
    pub alerts: Alerts,
    /// How long TickLet glows, and its sound lasts, when time is up.
    pub alert_secs: u8,
    /// The one sound that earlier versions had, if their file tells it.
    #[serde(skip_serializing, deserialize_with = "told")]
    pub alert_sound: Option<Option<String>>,
    #[serde(skip_serializing)]
    pub own_sound: Option<String>,
    /// `None` means the user cleared that shortcut.
    pub shortcuts: BTreeMap<Command, Option<Hotkey>>,
    pub clicks: ClickSetup,
    /// The top corner of the visible shape on its fixed edge, in physical pixels.
    pub position: Option<(i32, i32)>,
    pub fixed_edge: Anchor,
    pub snap: SnapSettings,
    pub away: AwaySettings,
    pub usage: UsageSettings,
    pub health: HealthSettings,
    pub focus: FocusSettings,
    pub privacy: PrivacySettings,
    pub tour: Tour,
    /// TickLet is on the screen.
    pub ticklet: bool,
    /// Where TickLet sits in the title bar of the settings window, from the left in hundredths. Nothing if it is below.
    pub seat_in_settings: Option<u8>,
    /// The size of the settings window, before display scaling. Nothing if the user never changed it.
    pub window: Option<(u16, u16)>,
    /// Everything rests, the timer as well.
    pub frozen_until: Option<Pause>,
    pub diagnostics: Diagnostics,
    pub updates: UpdateSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            version: upgrade::NOW,
            mode: Mode::Timer,
            duration_secs: 25 * 60,
            shows: Shows::default(),
            stopwatch_every_secs: 60,
            restarts: false,
            scrolls: false,
            shape: Shape::Pill,
            size: 100,
            snapped_look: SnappedLook::default(),
            ground: Ground::default(),
            ring: Ring::default(),
            theme: Theme::System,
            alerts: Alerts::default(),
            alert_secs: 2,
            alert_sound: None,
            own_sound: None,
            shortcuts: Command::ALL.iter().map(|c| (*c, c.default_key())).collect(),
            clicks: ClickSetup::default(),
            position: None,
            fixed_edge: Anchor::default(),
            snap: SnapSettings::default(),
            away: AwaySettings::default(),
            usage: UsageSettings::default(),
            health: HealthSettings::default(),
            focus: FocusSettings::default(),
            privacy: PrivacySettings::default(),
            tour: Tour::default(),
            ticklet: true,
            seat_in_settings: None,
            window: None,
            frozen_until: None,
            diagnostics: Diagnostics::default(),
            updates: UpdateSettings::default(),
        }
    }
}

impl Settings {
    pub const SIZES: std::ops::RangeInclusive<u8> = 75..=200;

    /// What the user has changed since then, for the detailed log.
    pub fn changes_since(&self, old: &Settings) -> Vec<Deed> {
        let (a, b) = (self, old);
        let timer = |s: &Settings| (s.mode, s.shows, s.duration_secs, s.stopwatch_every_secs, s.restarts, s.scrolls, s.alert_secs);
        [
            (a.ticklet && !b.ticklet, Deed::Shown),
            (!a.ticklet && b.ticklet, Deed::Hidden),
            ((a.position, a.fixed_edge) != (b.position, b.fixed_edge) || a.seat_in_settings != b.seat_in_settings, Deed::Moved),
            (timer(a) != timer(b), Deed::TimerSet),
            ((a.shape, a.theme, a.size, a.snapped_look, a.ground, a.ring) != (b.shape, b.theme, b.size, b.snapped_look, b.ground, b.ring), Deed::LookSet),
            (a.alerts != b.alerts, Deed::AlertsSet),
            (a.shortcuts != b.shortcuts, Deed::ShortcutsSet),
            (a.clicks != b.clicks, Deed::ClicksSet),
            (a.snap != b.snap || a.away != b.away, Deed::PlaceSet),
            (a.usage != b.usage, Deed::UsageSet),
            (a.health != b.health, Deed::HealthSet),
            (a.focus != b.focus, Deed::FocusSet),
            (a.updates != b.updates, Deed::UpdatesSet),
        ]
        .into_iter()
        .filter_map(|(changed, d)| changed.then_some(d))
        .collect()
    }

    /// Gives defaults when there is no usable file; a damaged one is set aside.
    /// The flag is true when a file is still there that could not be read or moved:
    /// call `set_aside` before saving, or its contents are lost.
    pub fn load(path: &Path) -> (Settings, bool) {
        let bytes = match read_patiently(path) {
            Ok(b) => b,
            Err(e) => return (Settings::default(), e.kind() != io::ErrorKind::NotFound),
        };
        match Settings::parse(&bytes) {
            Some(s) => (s, false),
            None => (Settings::default(), set_aside(path).is_err()),
        }
    }

    /// What a file says, with everything impossible put right. Nothing if the file is damaged.
    pub fn parse(bytes: &[u8]) -> Option<Settings> {
        let mut s: Settings = serde_json::from_slice(bytes).ok()?;
        upgrade::bring_up_to_date(&mut s);
        s.duration_secs = s.duration_secs.clamp(1, MAX_DURATION_SECS);
        s.stopwatch_every_secs = s.stopwatch_every_secs.clamp(1, MAX_DURATION_SECS);
        s.alert_secs = s.alert_secs.clamp(1, MAX_ALERT_SECS);
        s.position = s.position.map(|(x, y)| (x.clamp(-MAX_PLACE, MAX_PLACE), y.clamp(-MAX_PLACE, MAX_PLACE)));
        s.size = s.size.clamp(*Self::SIZES.start(), *Self::SIZES.end());
        s.alerts.repair(s.alert_secs);
        s.ring.repair();
        s.repair_shortcuts();
        s.snap.repair();
        s.away.repair();
        s.usage.repair();
        s.health.repair();
        s.focus.repair();
        s.seat_in_settings = s.seat_in_settings.map(|n| n.min(100));
        Some(s)
    }

    /// For another process of CountLet, which must not touch the file. Without a readable one,
    /// everything that needs consent is off.
    pub fn peek(path: &Path) -> Settings {
        read_patiently(path).ok().and_then(|b| Settings::parse(&b)).unwrap_or_default()
    }

    pub fn is_frozen(&self, wall: i64) -> bool {
        self.frozen_until.is_some_and(|p| p.lasts(wall))
    }

    /// CountLet has started. What was to last until then ends, unless it was only an update that closed it.
    /// Whether something has ended.
    pub fn restarted(&mut self) -> bool {
        let mut ended = false;
        if self.updates.installing.is_none() {
            for p in [&mut self.frozen_until, &mut self.health.paused_until] {
                ended |= p.take_if(|p| *p == Pause::Restart).is_some();
            }
        }
        ended
    }

    /// Pauses that are over leave nothing behind.
    pub fn forget_ended(&mut self, wall: i64) {
        self.usage.paused_until = self.usage.paused_until.filter(|t| wall < *t);
        for p in [&mut self.frozen_until, &mut self.health.paused_until] {
            *p = p.filter(|p| p.lasts(wall));
        }
    }

    /// When the next pause ends that a clock can tell.
    pub fn next_end(&self, wall: i64) -> Option<i64> {
        let ends = [self.frozen_until, self.health.paused_until].map(|p| p.map(Pause::end));
        let usage = self.usage.paused_until.filter(|_| self.usage.on);
        ends.into_iter().chain([usage]).flatten().filter(|t| *t > wall && *t < i64::MAX).min()
    }

    /// Whether the user's time is counted. Freezing is told elsewhere.
    pub fn tracks(&self, wall: i64) -> Tracks {
        let h = &self.health;
        match self.usage.paused_until.filter(|t| wall < *t) {
            _ if !self.usage.on => Tracks::Off(None),
            Some(end) => Tracks::Off(Some(Pause::Until(end))),
            None if h.is_paused(wall) && h.stops_tracking && !h.tracks_anyway => Tracks::Off(h.paused_until),
            None => Tracks::On,
        }
    }

    /// The reminders and limits work. They need usage tracking, whatever the user chose for themselves.
    pub fn reminds(&self) -> bool {
        self.usage.on && self.health.on
    }

    /// The same for the sleep schedule.
    pub fn sleeps(&self) -> bool {
        self.usage.on && self.health.sleep.on
    }

    /// What the thread that watches the user's time has to follow now. While CountLet is frozen, nothing is watched.
    pub fn to_watch(&self, wall: i64) -> (UsageSettings, HealthSettings) {
        let (mut usage, mut health) = (self.usage.clone(), self.health.clone());
        let ends = [self.frozen_until, if let Tracks::Off(p) = self.tracks(wall) { p } else { None }];
        usage.paused_until = ends.into_iter().flatten().map(Pause::end).chain(usage.paused_until).max();
        (health.on, health.sleep.on) = (self.reminds(), self.sleeps());
        // What is not tracked has no limit. It is kept for the time when it is tracked again.
        health.limits.retain(|l| if l.site { !usage.is_excepted_site(&l.name) } else { !usage.is_excepted(&l.name) });
        self.privacy.cover(&mut health.limits);
        health.passes = self.alerts.in_quiet();
        health.no_limit_notices = !self.has_alert(Alert::Limit);
        (usage, health)
    }

    /// Whether this alert is wanted. Each has one switch, wherever it is shown.
    pub fn has_alert(&self, a: Alert) -> bool {
        match a {
            Alert::Break => self.health.break_on,
            Alert::Spent => self.health.regular_on,
            Alert::Bedtime => self.health.sleep.notify || self.health.sleep.before,
            Alert::Failure => self.diagnostics.notify,
            _ => self.alerts.of(a).on,
        }
    }

    pub fn turn_alert(&mut self, a: Alert, on: bool) {
        match a {
            Alert::Break => self.health.break_on = on,
            Alert::Spent => self.health.regular_on = on,
            // On again, it is the notice at bedtime itself. The one before stays as it was chosen on its page.
            Alert::Bedtime => {
                let s = &mut self.health.sleep;
                (s.notify, s.before) = (on, on && s.before);
            }
            Alert::Failure => self.diagnostics.notify = on,
            _ => self.alerts.of_mut(a).on = on,
        }
    }

    /// Fills in missing shortcuts and replaces ones the settings page would never accept.
    fn repair_shortcuts(&mut self) {
        if self.shortcuts == first_shortcuts() {
            self.shortcuts.clear();
        }
        for c in Command::ALL {
            let key = self.shortcuts.entry(c).or_insert(c.default_key());
            if key.is_some_and(|k| !k.is_allowed()) {
                *key = c.default_key();
            }
        }
        // Windows gives a shortcut to one command only: the first keeps it.
        for (i, c) in Command::ALL.into_iter().enumerate() {
            let key = self.shortcuts[&c];
            if key.is_some() && Command::ALL[..i].iter().any(|first| self.shortcuts[first] == key) {
                self.shortcuts.insert(c, None);
            }
        }
    }

    /// Writes beside the old file first, so a crash cannot leave half a file.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        crate::replace_file(path, serde_json::to_string_pretty(self)?.as_bytes())
    }
}

/// Tells a missing value from one that says "nothing".
fn told<'a, T: Deserialize<'a>, D: serde::Deserializer<'a>>(d: D) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

/// Another program, such as a virus scanner, may hold the file for a moment.
fn read_patiently(path: &Path) -> io::Result<Vec<u8>> {
    for _ in 0..20 {
        match fs::read(path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => thread::sleep(Duration::from_millis(50)),
            done => return done,
        }
    }
    fs::read(path)
}

/// Keeps a file that could not be read, under another name.
pub fn set_aside(path: &Path) -> io::Result<()> {
    match fs::rename(path, path.with_file_name("settings.damaged.json")) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

pub fn duration_from_parts(h: u32, m: u32, s: u32) -> u32 {
    let total = u64::from(h) * 3600 + u64::from(m) * 60 + u64::from(s);
    total.clamp(1, MAX_DURATION_SECS.into()) as u32
}

#[cfg(test)]
mod tests;
