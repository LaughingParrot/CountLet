//! The user's choices, and the file that keeps them.

use crate::log::Deed;
use crate::{alerts::{Alert, Alerts}, browser::{self, Shown}, clicks::ClickSetup, engine::Mode, focus::FocusSettings, geometry::Anchor, hotkey::Hotkey, nights::Schedule, pages::PageNames, rules::{self, Kind, Rules}, upgrade};
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeMap, BTreeSet}, fs, io, path::Path, thread, time::Duration};

/// 99:59:59
pub const MAX_DURATION_SECS: u32 = 359_999;
pub const MAX_ALERT_SECS: u8 = 30;
pub const MAX_AWAY_MINS: u8 = 60;
pub const MAX_KEEP: u16 = 999;
/// Stands for the user's own sound. No file can have this name.
pub const OWN_SOUND: &str = "<own>";
/// Farther than any screen, and small enough for safe sums.
const MAX_PLACE: i32 = 100_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Command {
    StartPause,
    Stop,
    Restart,
    SwitchShape,
    Follow,
}

impl Command {
    pub const ALL: [Command; 5] =
        [Command::StartPause, Command::Stop, Command::Restart, Command::SwitchShape, Command::Follow];

    pub fn name(self) -> &'static str {
        match self {
            Command::StartPause => "Start / Pause",
            Command::Stop => "Stop",
            Command::Restart => "Restart",
            Command::SwitchShape => "Switch shape",
            Command::Follow => "Follow active window",
        }
    }

    pub fn detail(self) -> &'static str {
        match self {
            Command::StartPause => "Start, pause or resume",
            Command::Stop => "Stop and reset",
            Command::Restart => "Start over from the beginning",
            Command::SwitchShape => "Switch between the pill and disc",
            Command::Follow => "Turn Follow active window on or off",
        }
    }

    /// Alt and a number, which one hand reaches.
    pub fn default_key(self) -> Option<Hotkey> {
        let key = match self {
            Command::StartPause => b'1',
            Command::Restart => b'2',
            Command::Stop => b'3',
            Command::SwitchShape => b'4',
            Command::Follow => b'5',
        };
        Some(Hotkey { ctrl: false, alt: true, shift: false, win: false, key: key.into() })
    }
}

/// The defaults of earlier versions, each with Ctrl+Alt+Shift.
fn first_shortcuts() -> BTreeMap<Command, Option<Hotkey>> {
    let keys = [0x20, 0x08, b'B'.into(), b'P'.into(), b'F'.into()];
    Command::ALL.into_iter().zip(keys.map(|key| Some(Hotkey { shift: true, ..Hotkey::ctrl_alt(key) }))).collect()
}

/// What a key press means while a new shortcut is being recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recorded {
    /// Only Ctrl, Alt, Shift or Win so far.
    Waiting,
    Cancel,
    Clear,
    Refuse(String),
    Accept(Hotkey),
}

impl Recorded {
    /// What this key means while a shortcut is recorded.
    pub fn of(h: Hotkey) -> Recorded {
        const ESCAPE: u16 = 0x1B;
        const BACKSPACE: u16 = 0x08;
        let plain = !(h.ctrl || h.alt || h.shift || h.win);
        match h.key {
            0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5 => Recorded::Waiting,
            ESCAPE if plain => Recorded::Cancel,
            BACKSPACE if plain => Recorded::Clear,
            _ if !(h.ctrl || h.alt || h.win) => Recorded::Refuse("Add Ctrl, Alt or Win".into()),
            _ if !h.is_allowed() => Recorded::Refuse("This key can't be used".into()),
            _ => Recorded::Accept(h),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shape {
    Pill,
    Disc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Theme {
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unit {
    Days,
    Months,
    Years,
}

/// How long usage data is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Keep {
    Forever,
    For(u16, Unit),
}

impl Keep {
    /// `None` is forever.
    pub fn days(self) -> Option<u32> {
        match self {
            Keep::Forever => None,
            Keep::For(n, unit) => Some(
                u32::from(n)
                    * match unit {
                        Unit::Days => 1,
                        Unit::Months => 30,
                        Unit::Years => 365,
                    },
            ),
        }
    }

    /// Some data would be deleted at once.
    pub fn is_shorter_than(self, old: Keep) -> bool {
        self.days().unwrap_or(u32::MAX) < old.days().unwrap_or(u32::MAX)
    }

    pub fn text(self) -> String {
        let Keep::For(n, unit) = self else { return "forever".into() };
        let unit = match unit {
            Unit::Days => "day",
            Unit::Months => "month",
            Unit::Years => "year",
        };
        format!("{n} {unit}{}", if n == 1 { "" } else { "s" })
    }

    pub fn repaired(self) -> Keep {
        match self {
            Keep::For(n, unit) => Keep::For(n.clamp(1, MAX_KEEP), unit),
            forever => forever,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UsageSettings {
    pub on: bool,
    /// UTC in milliseconds.
    pub paused_until: Option<i64>,
    pub away_mins: u8,
    pub keep: Keep,
    /// Apps that are never recorded.
    #[serde(deserialize_with = "rules::read_apps", serialize_with = "rules::write")]
    pub hidden_apps: Rules,
    #[serde(deserialize_with = "rules::read_sites", serialize_with = "rules::write")]
    pub hidden_sites: Rules,
    /// Save the sites that a browser with the extension shows.
    pub sites: bool,
    /// Parts of sites whose time is counted by itself, such as `video.example/shorts`.
    pub addresses: BTreeSet<String>,
    /// Where the time on pages of the browser itself counts.
    pub pages: PageNames,
    /// Save that a private browser window was in front.
    pub private: bool,
    pub ai: AiSettings,
    /// How earlier versions kept what is never recorded.
    #[serde(skip_serializing)]
    pub excepted: BTreeSet<String>,
    #[serde(skip_serializing)]
    pub excepted_sites: BTreeSet<String>,
}

/// What an AI app on this computer may read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AiSettings {
    pub on: bool,
    pub sites: bool,
    pub private: bool,
}

impl Default for UsageSettings {
    fn default() -> Self {
        UsageSettings {
            on: false,
            paused_until: None,
            away_mins: 5,
            keep: Keep::For(1, Unit::Years),
            hidden_apps: Rules::new(Kind::Apps, ""),
            hidden_sites: Rules::new(Kind::Sites, ""),
            sites: false,
            addresses: BTreeSet::new(),
            pages: PageNames::default(),
            private: false,
            ai: AiSettings::default(),
            excepted: BTreeSet::new(),
            excepted_sites: BTreeSet::new(),
        }
    }
}

impl UsageSettings {
    /// The browser extension looks through them at each page.
    pub const MOST_ADDRESSES: usize = 50;

    pub fn is_excepted(&self, exe: &str) -> bool {
        self.hidden_apps.matches(exe)
    }

    pub fn is_excepted_site(&self, name: &str) -> bool {
        self.hidden_sites.matches(name)
    }

    /// Whether this may be written down now.
    pub fn records(&self, shown: &Shown) -> bool {
        match shown {
            Shown::Private => self.private,
            Shown::Page(_) => self.sites,
            Shown::Site(name) => self.sites && !self.is_excepted_site(name),
        }
    }

    /// Whether an AI app may read this. Sharing always needs its own consent, on top of the one for saving.
    pub fn shares(&self, shown: &Shown) -> bool {
        let agreed = match shown {
            Shown::Private => self.ai.private,
            Shown::Site(_) | Shown::Page(_) => self.ai.sites,
        };
        self.ai.on && agreed && self.records(shown)
    }

    /// Whether browsers have anything to tell.
    pub fn needs_browsers(&self) -> bool {
        self.on && (self.sites || self.private)
    }

    pub fn is_paused(&self, wall: i64) -> bool {
        self.paused_until.is_some_and(|until| wall < until)
    }

    pub fn runs_at(&self, wall: i64) -> bool {
        self.on && !self.is_paused(wall)
    }

    fn repair(&mut self) {
        self.away_mins = self.away_mins.clamp(1, MAX_AWAY_MINS);
        self.keep = self.keep.repaired();
        self.addresses.retain(|a| a.contains('/') && browser::typed_address(a).as_ref() == Some(a));
        while self.addresses.len() > Self::MOST_ADDRESSES {
            self.addresses.pop_last();
        }
        self.pages.repair();
        // What is not saved cannot be shared, and saving it again must not share it silently.
        self.ai.sites &= self.sites;
        self.ai.private &= self.private;
        for exe in std::mem::take(&mut self.excepted) {
            self.hidden_apps.add(exe.trim());
        }
        for name in std::mem::take(&mut self.excepted_sites).iter().filter_map(|s| browser::site(s)) {
            self.hidden_sites.add(&name);
        }
    }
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

/// A daily limit for an app or a website.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limit {
    pub site: bool,
    /// The file name of the app or the name of the website, in lower case.
    pub name: String,
    /// What the user reads.
    pub title: String,
    pub mins: u16,
    /// Covers the app or website at the limit, instead of only a notice.
    #[serde(default)]
    pub pause: bool,
    /// The user needs it without a limit until then. UTC in milliseconds.
    #[serde(default)]
    pub free_until: Option<i64>,
}

impl Limit {
    /// Never for longer than a day, even if the clock was wrong when the user chose it.
    pub fn is_free(&self, wall: i64) -> bool {
        const LONGEST_DAY: i64 = 25 * 3_600_000;
        self.free_until.is_some_and(|until| (1..=LONGEST_DAY).contains(&(until - wall)))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SleepSettings {
    pub on: bool,
    /// Minutes since midnight.
    pub bed: u16,
    pub wake: u16,
    /// Say it when the computer is used during sleep time.
    pub notify: bool,
    /// Say it half an hour earlier.
    pub before: bool,
    /// Take the colours off the screen during sleep time.
    pub gray: bool,
    /// Already half an hour earlier.
    pub gray_early: bool,
}

impl Default for SleepSettings {
    fn default() -> Self {
        SleepSettings { on: false, bed: 23 * 60 + 30, wake: 7 * 60, notify: false, before: false, gray: false, gray_early: false }
    }
}

impl SleepSettings {
    pub fn schedule(&self) -> Schedule {
        Schedule { bed: self.bed, wake: self.wake }
    }

    /// Whether the colours are off at this second of the day, and in how many seconds that changes. Nothing if
    /// the user does not want it at all.
    pub fn gray_at(&self, secs_of_day: u32) -> Option<(bool, u32)> {
        const DAY: u32 = 24 * 3600;
        if !self.on || !self.gray {
            return None;
        }
        let early = if self.gray_early { 30 } else { 0 };
        // A night that would begin before the last one has ended has no day in between.
        let length = (u32::from(self.schedule().length()) + early).min(24 * 60 - 1) * 60;
        let into = (secs_of_day + 2 * DAY - (u32::from(self.wake) * 60 + DAY - length)) % DAY;
        Some(if into < length { (true, length - into) } else { (false, DAY - into) })
    }
}

/// Reminders about long screen time and late nights.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HealthSettings {
    pub on: bool,
    pub break_on: bool,
    pub break_mins: u16,
    pub regular_on: bool,
    pub regular_secs: u32,
    /// Apps without regular reminders.
    #[serde(deserialize_with = "rules::read_apps", serialize_with = "rules::write")]
    pub regular_except: Rules,
    pub limits: Vec<Limit>,
    /// UTC in milliseconds.
    pub paused_until: Option<i64>,
    pub quiet_in_full: bool,
    pub quiet_in_calls: bool,
    /// Nothing is said while one of these is in front.
    #[serde(deserialize_with = "rules::read_apps", serialize_with = "rules::write")]
    pub quiet_apps: Rules,
    pub quiet_in_games: bool,
    /// What looks like a game to CountLet, but is none to the user. File names in lower case.
    pub not_games: BTreeSet<String>,
    pub sleep: SleepSettings,
    /// How long a break lasts.
    pub rest_mins: u8,
    /// A break covers all screens and pauses what plays.
    pub rest_covers: bool,
    /// A break begins by itself, after a countdown.
    pub rest_alone: bool,
    /// How long that countdown is.
    pub rest_notice_secs: u16,
    /// Alerts that are told also during do not disturb. Only for the thread that watches, see `Settings::to_watch`.
    #[serde(skip)]
    pub passes: BTreeSet<Alert>,
    #[serde(skip)]
    pub no_limit_notices: bool,
}

impl Default for HealthSettings {
    fn default() -> Self {
        HealthSettings {
            on: false,
            break_on: false,
            break_mins: 50,
            regular_on: false,
            regular_secs: 30 * 60,
            regular_except: Rules::new(Kind::Apps, ""),
            limits: Vec::new(),
            paused_until: None,
            quiet_in_full: true,
            quiet_in_calls: true,
            quiet_apps: Rules::new(Kind::Apps, ""),
            quiet_in_games: true,
            not_games: BTreeSet::new(),
            sleep: SleepSettings::default(),
            rest_mins: 5,
            rest_covers: true,
            rest_alone: false,
            rest_notice_secs: 20,
            passes: BTreeSet::new(),
            no_limit_notices: false,
        }
    }
}

impl HealthSettings {
    pub const REGULAR: std::ops::RangeInclusive<u32> = 5..=12 * 3600;
    /// Minutes.
    pub const BREAK: std::ops::RangeInclusive<u16> = 1..=12 * 60;
    pub const MOST_LIMITS: usize = 50;
    pub const REST: std::ops::RangeInclusive<u8> = 1..=60;
    pub const NOTICE: std::ops::RangeInclusive<u16> = 5..=5 * 60;

    /// Whether the usage thread has anything to watch for.
    pub fn is_active(&self) -> bool {
        self.on || self.sleep.on
    }

    pub fn is_paused(&self, wall: i64) -> bool {
        self.paused_until.is_some_and(|until| wall < until)
    }

    /// One limit for each app or website.
    pub fn set_limit(&mut self, l: Limit) {
        match self.limits.iter().position(|old| old.site == l.site && old.name == l.name) {
            Some(i) => self.limits[i] = l,
            None if self.limits.len() < Self::MOST_LIMITS => self.limits.push(l),
            None => {}
        }
    }

    fn repair(&mut self) {
        self.break_mins = self.break_mins.clamp(*Self::BREAK.start(), *Self::BREAK.end());
        self.regular_secs = self.regular_secs.clamp(*Self::REGULAR.start(), *Self::REGULAR.end());
        self.rest_mins = self.rest_mins.clamp(*Self::REST.start(), *Self::REST.end());
        self.rest_notice_secs = self.rest_notice_secs.clamp(*Self::NOTICE.start(), *Self::NOTICE.end());
        for mut l in std::mem::take(&mut self.limits) {
            l.name = l.name.trim().to_lowercase();
            l.mins = l.mins.clamp(1, 24 * 60);
            if !l.name.is_empty() {
                self.set_limit(l);
            }
        }
        let day = 24 * 60;
        if self.sleep.bed >= day || self.sleep.wake >= day || self.sleep.bed == self.sleep.wake {
            let usual = SleepSettings::default();
            (self.sleep.bed, self.sleep.wake) = (usual.bed, usual.wake);
        }
    }
}

/// Where the user last put the widget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Place {
    Free,
    TitleBar,
    Taskbar,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SnapSettings {
    pub title_bar: bool,
    pub follow: bool,
    pub taskbar: bool,
    pub place: Place,
    /// The chosen spot for each program: its file name, and the distance from the right end of the bar.
    pub spots: BTreeMap<String, i32>,
    /// Where on the screens the taskbar is that was chosen. Every screen can have one.
    pub taskbar_at: Option<(i32, i32)>,
}

impl Default for SnapSettings {
    fn default() -> Self {
        SnapSettings { title_bar: true, follow: true, taskbar: true, place: Place::TitleBar, spots: BTreeMap::new(), taskbar_at: None }
    }
}

impl SnapSettings {
    /// Stands for the taskbar among the programs. No file can have this name.
    pub const TASKBAR: &str = "<taskbar>";
    const MOST_SPOTS: usize = 200;

    pub fn remember(&mut self, app: &str, spot: i32) {
        let app = app.to_lowercase();
        if self.spots.len() >= Self::MOST_SPOTS && !self.spots.contains_key(&app) {
            self.spots.pop_first();
        }
        self.spots.insert(app, spot);
    }

    pub fn spot(&self, app: &str) -> Option<i32> {
        self.spots.get(&app.to_lowercase()).copied()
    }

    fn repair(&mut self) {
        self.spots.retain(|app, spot| !app.is_empty() && (0..=MAX_PLACE).contains(spot));
        while self.spots.len() > Self::MOST_SPOTS {
            self.spots.pop_first();
        }
        self.taskbar_at = self.taskbar_at.filter(|(x, y)| [x, y].iter().all(|n| (-MAX_PLACE..=MAX_PLACE).contains(*n)));
        let possible = match self.place {
            Place::Free => true,
            Place::TitleBar => self.title_bar,
            Place::Taskbar => self.taskbar,
        };
        if !possible {
            self.place = Place::Free;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WhenFloating {
    Fade,
    FadeAndMove,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WhenFull {
    Faint,
    Notify,
    /// As everywhere else.
    Normal,
}

/// Staying out of the way.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AwaySettings {
    pub on: bool,
    pub floating: WhenFloating,
    pub full: WhenFull,
    /// The question about full screen is asked only once.
    pub asked: bool,
    /// Where the widget sits over each full-screen program: the distance of its right edge and its top
    /// from the top right corner of the screen.
    pub spots: BTreeMap<String, (i32, i32)>,
}

impl Default for AwaySettings {
    fn default() -> Self {
        AwaySettings {
            on: true,
            floating: WhenFloating::Fade,
            full: WhenFull::Faint,
            asked: false,
            spots: BTreeMap::new(),
        }
    }
}

impl AwaySettings {
    const MOST_SPOTS: usize = 200;

    /// Whether something happens in full screen. This does not depend on `on`, which is about work beside the widget.
    pub fn minds_full_screen(&self) -> bool {
        self.full != WhenFull::Normal
    }

    pub fn is_active(&self) -> bool {
        self.on || self.minds_full_screen()
    }

    pub fn remember(&mut self, app: &str, spot: (i32, i32)) {
        let app = app.to_lowercase();
        if self.spots.len() >= Self::MOST_SPOTS && !self.spots.contains_key(&app) {
            self.spots.pop_first();
        }
        self.spots.insert(app, spot);
    }

    pub fn spot(&self, app: &str) -> Option<(i32, i32)> {
        self.spots.get(&app.to_lowercase()).copied()
    }

    fn repair(&mut self) {
        let far = 0..=MAX_PLACE;
        self.spots.retain(|app, (x, y)| !app.is_empty() && far.contains(x) && far.contains(y));
        while self.spots.len() > Self::MOST_SPOTS {
            self.spots.pop_first();
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Which version of the file this is, see `upgrade`. Files of 1.0.1 and earlier have none.
    #[serde(default)]
    pub version: u32,
    pub mode: Mode,
    pub duration_secs: u32,
    /// The stopwatch alerts, and its ring is full, each time it has run this long.
    pub stopwatch_every_secs: u32,
    /// The timer begins again by itself when time is up.
    pub restarts: bool,
    pub shape: Shape,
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
    /// TickLet is on the screen.
    pub ticklet: bool,
    /// Where TickLet sits in the title bar of the settings window, from the left in hundredths. Nothing if it is below.
    pub seat_in_settings: Option<u8>,
    /// The size of the settings window, before display scaling. Nothing if the user never changed it.
    pub window: Option<(u16, u16)>,
    /// Everything but the timer rests until then. UTC in milliseconds.
    pub frozen_until: Option<i64>,
    pub diagnostics: Diagnostics,
    pub updates: UpdateSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            version: upgrade::NOW,
            mode: Mode::Timer,
            duration_secs: 25 * 60,
            stopwatch_every_secs: 60,
            restarts: false,
            shape: Shape::Pill,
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
    /// What the user has changed since then, for the detailed log.
    pub fn changes_since(&self, old: &Settings) -> Vec<Deed> {
        let (a, b) = (self, old);
        let timer = |s: &Settings| (s.mode, s.duration_secs, s.stopwatch_every_secs, s.restarts, s.alert_secs);
        [
            (a.ticklet && !b.ticklet, Deed::Shown),
            (!a.ticklet && b.ticklet, Deed::Hidden),
            ((a.position, a.fixed_edge) != (b.position, b.fixed_edge) || a.seat_in_settings != b.seat_in_settings, Deed::Moved),
            (timer(a) != timer(b), Deed::TimerSet),
            ((a.shape, a.theme) != (b.shape, b.theme), Deed::LookSet),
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
        s.alerts.repair();
        s.repair_shortcuts();
        s.snap.repair();
        s.away.repair();
        s.usage.repair();
        s.health.repair();
        s.focus.repair();
        s.seat_in_settings = s.seat_in_settings.map(|n| n.min(100));
        // Without tracking, nothing knows how long an app was used.
        s.health.on &= s.usage.on;
        s.health.sleep.on &= s.usage.on;
        Some(s)
    }

    /// For another process of CountLet, which must not touch the file. Without a readable one,
    /// everything that needs consent is off.
    pub fn peek(path: &Path) -> Settings {
        read_patiently(path).ok().and_then(|b| Settings::parse(&b)).unwrap_or_default()
    }

    pub fn is_frozen(&self, wall: i64) -> bool {
        self.frozen_until.is_some_and(|until| wall < until)
    }

    /// What the thread that watches the user's time has to follow now. While CountLet is frozen, nothing is watched.
    pub fn to_watch(&self, wall: i64) -> (UsageSettings, HealthSettings) {
        let (mut usage, mut health) = (self.usage.clone(), self.health.clone());
        if self.is_frozen(wall) {
            usage.paused_until = usage.paused_until.max(self.frozen_until);
        }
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

/// The defaults of 1.0 and 1.1: Alt+Shift with Space and Backspace, and none for the others.
pub(crate) fn second_shortcuts() -> BTreeMap<Command, Option<Hotkey>> {
    let key = |key| Some(Hotkey { ctrl: false, alt: true, shift: true, win: false, key });
    Command::ALL.into_iter().zip([key(0x20), key(0x08), None, None, None]).collect()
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
mod tests {
    use super::*;
    use crate::clicks::{Click, ClickAction, Column};
    use std::path::PathBuf;

    fn file(name: &str, text: Option<&str>) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("countlet-test-{}-{name}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        if let Some(t) = text {
            fs::write(dir.join("settings.json"), t).unwrap();
        }
        dir.join("settings.json")
    }

    #[test]
    fn shortcut_names_start_every_word_with_a_capital() {
        assert_eq!(Command::ALL.map(Command::name), ["Start / Pause", "Stop", "Restart", "Switch shape", "Follow active window"]);
    }

    #[test]
    fn defaults() {
        let s = Settings::default();
        assert_eq!((s.mode, s.duration_secs, s.shape, s.theme), (Mode::Timer, 1500, Shape::Pill, Theme::System));
        assert_eq!(
            (s.alerts.of(Alert::TimeUp).sound.as_deref(), s.alert_secs, s.position),
            (Some("<soft chime>"), 2, None)
        );
        let keys = Command::ALL.map(|c| s.shortcuts[&c].map(|k| k.labels().join("+")).unwrap_or_default());
        assert_eq!(keys, ["Alt+1", "Alt+3", "Alt+2", "Alt+4", "Alt+5"]);
        assert!(Command::ALL.iter().filter_map(|c| c.default_key()).all(|k| k.is_allowed()));
    }

    #[test]
    fn the_first_shortcuts_give_way_but_chosen_ones_stay() {
        let mut old = Settings { shortcuts: first_shortcuts(), ..Default::default() };
        let path = file("first-keys", None);
        old.save(&path).unwrap();
        assert_eq!(Settings::load(&path).0.shortcuts, Settings::default().shortcuts);
        old.shortcuts.insert(Command::Follow, None);
        old.save(&path).unwrap();
        assert_eq!(Settings::load(&path).0.shortcuts, old.shortcuts);
    }

    #[test]
    fn round_trip() {
        let path = file("round", None).with_file_name("new-folder").join("settings.json");
        let mut s = Settings {
            mode: Mode::Stopwatch,
            duration_secs: 90,
            position: Some((-5, 7)),
            ..Default::default()
        };
        s.alerts.of_mut(Alert::TimeUp).sound = None;
        s.shortcuts.insert(Command::Stop, None);
        s.clicks.all.set(Click::Ctrl, Column::Ready, ClickAction::SwitchShape);
        s.save(&path).unwrap();
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path), (s, false));
    }

    #[test]
    fn health_starts_off_and_is_repaired() {
        let of = |json: &str| Settings::load(&file("health", Some(json))).0;
        let h = of("{}").health;
        assert!(!h.on && !h.sleep.on && !h.break_on && !h.regular_on && h.quiet_in_full && h.quiet_in_calls);
        assert!(!of(r#"{"health":{"on":true,"sleep":{"on":true}}}"#).health.is_active(), "it needs usage tracking");
        let h = of(
            r#"{"usage":{"on":true},"health":{"on":true,"regular_secs":0,"break_mins":0,"quiet_apps":"Game.exe",
            "limits":[{"site":false,"name":" A.exe","title":"A","mins":0},{"site":false,"name":"a.EXE","title":"A","mins":60},
            {"site":true,"name":"","title":"","mins":5}],"sleep":{"on":true,"bed":5000,"wake":1}}}"#,
        )
        .health;
        assert_eq!((h.on, h.regular_secs, h.break_mins, h.limits.len()), (true, 5, 1, 1));
        assert_eq!((h.limits[0].name.as_str(), h.limits[0].mins), ("a.exe", 60));
        assert_eq!((h.sleep.bed, h.sleep.wake), (1410, 420));
        assert!(h.quiet_apps.matches("game.exe"));
    }

    #[test]
    fn each_alert_has_one_switch() {
        for a in Alert::ALL {
            let mut s = Settings::default();
            for on in [true, false, true] {
                s.turn_alert(a, on);
                assert_eq!(s.has_alert(a), on, "{a:?}");
            }
        }
        let mut s = Settings::default();
        s.turn_alert(Alert::Break, true);
        s.turn_alert(Alert::Failure, false);
        assert!(s.health.break_on && !s.diagnostics.notify, "the same as on their pages");
        s.health.sleep.before = true;
        assert!(s.has_alert(Alert::Bedtime));
        s.turn_alert(Alert::Bedtime, false);
        assert!(!s.health.sleep.before && !s.health.sleep.notify);
    }

    #[test]
    fn frozen_means_that_nothing_is_watched_for_the_longer_time() {
        let mut s = Settings { frozen_until: Some(100), ..Default::default() };
        s.usage.on = true;
        let runs = |s: &Settings, at| s.to_watch(at).0.runs_at(at);
        assert!(!runs(&s, 99) && runs(&s, 100) && s.usage.runs_at(99), "the settings themselves stay as they are");
        s.usage.paused_until = Some(500);
        assert!(!runs(&s, 99) && !runs(&s, 499) && runs(&s, 500));
        let h = s.to_watch(0).1;
        assert_eq!((h.passes, h.no_limit_notices), ([Alert::TimeUp, Alert::Interval].into(), false));
        s.turn_alert(Alert::Limit, false);
        assert!(s.to_watch(0).1.no_limit_notices);
    }

    #[test]
    fn gray_from_bedtime_to_wake_time() {
        let at = |h: u32, m: u32| (h * 60 + m) * 60;
        let mut s = SleepSettings { on: true, gray: true, bed: 23 * 60 + 30, wake: 7 * 60, ..Default::default() };
        assert_eq!(s.gray_at(at(23, 29)), Some((false, 60)));
        assert_eq!(s.gray_at(at(23, 30)), Some((true, at(7, 30))));
        assert_eq!(s.gray_at(at(6, 59)), Some((true, 60)));
        assert_eq!(s.gray_at(at(7, 0)), Some((false, at(16, 30))));
        s.gray_early = true;
        assert_eq!((s.gray_at(at(22, 59)), s.gray_at(at(23, 0))), (Some((false, 60)), Some((true, at(8, 0)))));
        // A schedule after midnight, and one that leaves almost no day.
        let late = SleepSettings { bed: 60, wake: 9 * 60, gray_early: false, ..s };
        assert_eq!((late.gray_at(at(0, 59)), late.gray_at(at(1, 0))), (Some((false, 60)), Some((true, at(8, 0)))));
        let all = SleepSettings { bed: 7 * 60 + 1, ..s };
        assert!(all.gray_at(at(7, 0)).is_some_and(|(_, next)| next > 0));
        assert_eq!(SleepSettings { gray: false, ..s }.gray_at(0), None);
        assert_eq!(SleepSettings { on: false, ..s }.gray_at(0), None);
    }

    #[test]
    fn the_stopwatch_alerts_every_minute_at_first() {
        assert_eq!(Settings::load(&file("no-interval", Some("{}"))).0.stopwatch_every_secs, 60);
    }

    #[test]
    fn snapping_starts_on_and_keeps_only_possible_places() {
        let of = |json: &str| Settings::load(&file("snap", Some(json))).0;
        assert_eq!(of("{}").snap, SnapSettings::default());
        assert_eq!(of(r#"{"snap":{"title_bar":false}}"#).snap.place, Place::Free);
        assert_eq!(of(r#"{"snap":{"title_bar":false,"place":"Taskbar"}}"#).snap.place, Place::Taskbar);
        assert_eq!(of(r#"{"snap":{"taskbar":false,"place":"Taskbar"}}"#).snap.place, Place::Free);
        assert_eq!(of(r#"{"snap":{"taskbar_at":[-1900,1060]}}"#).snap.taskbar_at, Some((-1900, 1060)));
        for far in ["[2000000,5]", "[5,-2147483648]", "[-2147483648,5]"] {
            assert_eq!(of(&format!(r#"{{"snap":{{"taskbar_at":{far}}}}}"#)).snap.taskbar_at, None);
        }
        let s = of(r#"{"snap":{"spots":{"a.exe":5,"b.exe":-1,"":7,"c.exe":2000000}},"away":{"spots":{"a.exe":[1,-2],"b.exe":[1,2]}}}"#);
        assert_eq!(s.snap.spots.into_iter().collect::<Vec<_>>(), [("a.exe".to_string(), 5)]);
        assert_eq!(s.away.spots.into_iter().collect::<Vec<_>>(), [("b.exe".to_string(), (1, 2))]);
    }

    #[test]
    fn spots_ignore_capitals_and_never_grow_without_end() {
        let mut s = SnapSettings::default();
        s.remember("Code.EXE", 3);
        assert_eq!((s.spot("code.exe"), s.spot("other.exe")), (Some(3), None));
        let mut a = AwaySettings::default();
        for i in 0..500 {
            s.remember(&format!("{i:03}.exe"), i);
            a.remember(&format!("{i:03}.exe"), (i, i));
        }
        assert_eq!((s.spots.len(), a.spots.len()), (200, 200));
        assert_eq!((s.spot("499.exe"), a.spot("499.EXE")), (Some(499), Some((499, 499))));
    }

    #[test]
    fn tracking_is_off_at_first() {
        for json in ["{}", r#"{"duration_secs":60,"alert_secs":2}"#, r#"{"usage":{"files":true}}"#] {
            let u = Settings::load(&file("usage", Some(json))).0.usage;
            assert_eq!(
                (u.on, u.paused_until, u.away_mins, u.keep, u.hidden_apps.count()),
                (false, None, 5, Keep::For(1, Unit::Years), 0)
            );
        }
    }

    #[test]
    fn an_ai_reads_only_what_the_user_shares() {
        let site = Shown::Site("a.org".into());
        let mut u = UsageSettings { sites: true, private: true, ..Default::default() };
        assert!(!u.ai.on && !u.shares(&site) && !u.shares(&Shown::Private), "nothing at first");
        u.ai.sites = true;
        assert!(!u.shares(&site), "the main switch is off");
        u.ai.on = true;
        assert!(u.shares(&site) && !u.shares(&Shown::Private));
        u.hidden_sites.add("a.org");
        assert!(!u.shares(&site));
        let json = r#"{"usage":{"sites":false,"private":true,"ai":{"on":true,"sites":true,"private":true}}}"#;
        let path = file("usage-ai", Some(json));
        let ai = Settings::peek(&path).usage.ai;
        assert_eq!((ai.on, ai.sites, ai.private), (true, false, true));
        let bad = file("usage-ai-bad", Some("{\"usage\":{\"ai\":{\"on\":tru"));
        assert!(!Settings::peek(&bad).usage.ai.on && bad.exists(), "a damaged file is only looked at");
    }

    #[test]
    fn what_a_browser_shows_is_saved_only_with_consent() {
        let mut u = UsageSettings::default();
        let site = |n: &str| Shown::Site(n.into());
        assert!(!u.records(&site("a.org")) && !u.records(&Shown::Private) && !u.needs_browsers());
        u.sites = true;
        u.hidden_sites.add("bank.com");
        assert!(u.records(&site("a.org")) && !u.records(&site("bank.com")) && !u.records(&Shown::Private));
        assert!(!u.records(&site("online.bank.com")) && u.records(&site("mybank.com")) && u.records(&site("com")));
        assert!(!u.needs_browsers(), "tracking itself is off");
        u.on = true;
        assert!(u.needs_browsers());
        let json = r#"{"usage":{"excepted_sites":["WWW.Bank.com","http://x/y"," "]}}"#;
        let u = Settings::load(&file("usage-sites", Some(json))).0.usage;
        assert_eq!(u.hidden_sites.text(), "bank.com\n");
    }

    #[test]
    fn limits_for_usage() {
        let of = |json: &str| Settings::load(&file("usage-limits", Some(json))).0.usage;
        let u = of(r#"{"usage":{"away_mins":0,"keep":{"For":[0,"Days"]},"excepted":["Discord.EXE"," "]}}"#);
        assert_eq!((u.away_mins, u.keep), (1, Keep::For(1, Unit::Days)));
        assert!(u.is_excepted("discord.exe") && u.hidden_apps.count() == 1);
        let u = of(r#"{"usage":{"away_mins":200,"keep":{"For":[5000,"Years"]}}}"#);
        assert_eq!((u.away_mins, u.keep), (60, Keep::For(999, Unit::Years)));
        assert_eq!(of(r#"{"usage":{"keep":"Forever"}}"#).keep, Keep::Forever);
    }

    #[test]
    fn exclusion_rules_are_saved_as_written() {
        let old = r#"{"usage":{"excepted":["!odd.exe","b.exe"],"hidden_apps":"! mine\n*game*\n/(broken/"}}"#;
        let path = file("usage-rules", Some(old));
        let s = Settings::load(&path).0;
        assert_eq!(s.usage.hidden_apps.text(), "! mine\n*game*\n/(broken/\n/^!odd\\.exe$/\nb.exe\n");
        assert!(s.usage.is_excepted("!ODD.exe") && s.usage.is_excepted("b.exe") && s.usage.is_excepted("gamebar.exe"));
        s.save(&path).unwrap();
        assert!(!fs::read_to_string(&path).unwrap().contains("excepted"), "earlier lists are gone");
        assert_eq!(Settings::load(&path).0, s);
        assert_eq!(Settings::peek(&path).usage, s.usage);
    }

    #[test]
    fn a_pause_ends_by_itself() {
        let mut u = UsageSettings { on: true, paused_until: Some(1000), ..Default::default() };
        assert_eq!([u.runs_at(999), u.runs_at(1000)], [false, true]);
        u.on = false;
        assert!(!u.runs_at(1000));
    }

    #[test]
    fn keeping_time() {
        use Unit::*;
        let texts = [(1, Years), (2, Years), (1, Days), (11, Months)].map(|(n, u)| Keep::For(n, u).text());
        assert_eq!(texts, ["1 year", "2 years", "1 day", "11 months"]);
        assert_eq!(Keep::Forever.text(), "forever");
        assert_eq!([Keep::For(2, Months).days(), Keep::Forever.days()], [Some(60), None]);
        assert!(Keep::For(11, Months).is_shorter_than(Keep::For(1, Years)));
        assert!(Keep::For(999, Years).is_shorter_than(Keep::Forever));
        assert!(!Keep::For(1, Years).is_shorter_than(Keep::For(365, Days)));
        assert!(!Keep::Forever.is_shorter_than(Keep::Forever));
    }

    #[test]
    fn missing_and_old_files() {
        assert_eq!(Settings::load(&file("missing", None)), (Settings::default(), false));
        let (s, damaged) = Settings::load(&file("old", Some(r#"{"duration_secs":60,"shortcuts":{"Stop":null}}"#)));
        assert!(!damaged);
        assert_eq!(s.duration_secs, 60);
        assert_eq!(s.shortcuts[&Command::Stop], None);
        assert_eq!(s.shortcuts[&Command::Restart], Settings::default().shortcuts[&Command::Restart]);
    }

    #[test]
    fn damaged_file() {
        let path = file("damaged", Some("{oops"));
        assert_eq!(Settings::load(&path), (Settings::default(), false));
        assert!(!path.exists());
        assert_eq!(fs::read_to_string(path.with_file_name("settings.damaged.json")).unwrap(), "{oops");
    }

    #[test]
    fn a_file_that_is_not_text_is_set_aside() {
        let path = file("not-text", Some(""));
        fs::write(&path, b"{\xff\xfe").unwrap();
        assert_eq!(Settings::load(&path), (Settings::default(), false));
        assert_eq!(fs::read(path.with_file_name("settings.damaged.json")).unwrap(), b"{\xff\xfe");
    }

    #[cfg(windows)]
    #[test]
    fn a_file_in_use_is_never_lost() {
        use std::os::windows::fs::OpenOptionsExt;
        let path = file("in-use", Some(r#"{"duration_secs":60}"#));
        let lock = |p: &Path| fs::OpenOptions::new().read(true).share_mode(0).open(p).unwrap();

        // Free again after a moment: read as usual.
        let held = lock(&path);
        let free = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(150));
            drop(held);
        });
        let (s, in_the_way) = Settings::load(&path);
        free.join().unwrap();
        assert_eq!((s.duration_secs, in_the_way), (60, false));

        // Never free: the caller learns that the file must be set aside before saving.
        let held = lock(&path);
        assert_eq!(Settings::load(&path), (Settings::default(), true));
        assert!(set_aside(&path).is_err());
        drop(held);
        set_aside(&path).unwrap();
        assert!(fs::read_to_string(path.with_file_name("settings.damaged.json")).unwrap().contains("60"));
    }

    #[test]
    fn limits() {
        for (json, secs, alert) in [
            (r#"{"duration_secs":0,"alert_secs":0,"stopwatch_every_secs":0}"#, 1, 1),
            (r#"{"duration_secs":400000,"alert_secs":99}"#, 359_999, 30),
        ] {
            let (s, _) = Settings::load(&file("limits", Some(json)));
            assert_eq!((s.duration_secs, s.alert_secs), (secs, alert));
            assert!((1..=MAX_DURATION_SECS).contains(&s.stopwatch_every_secs));
        }
    }

    #[test]
    fn impossible_places_in_the_file_are_limited() {
        let json = r#"{"position":[2147483647,-2147483648]}"#;
        let (s, _) = Settings::load(&file("far", Some(json)));
        assert_eq!(s.position, Some((100_000, -100_000)));
        let (s, _) = Settings::load(&file("near", Some(r#"{"position":[-1280,40]}"#)));
        assert_eq!(s.position, Some((-1280, 40)));
    }

    #[test]
    fn the_users_own_sound_always_has_a_name() {
        let own = |json: &str| Settings::load(&file("own", Some(json))).0.alerts.of(Alert::TimeUp).clone();
        let l = own(r#"{"alert_sound":"<own>","own_sound":"Bell.mp3"}"#);
        assert_eq!((l.sound.as_deref(), l.own.as_deref()), (Some(OWN_SOUND), Some("Bell.mp3")));
        assert_eq!(own(r#"{"alert_sound":"<own>"}"#).own.as_deref(), Some("Your sound"));
        assert_eq!(own(r#"{"alert_sound":"tada.wav"}"#).own, None);
        // Older files know nothing about it.
        assert_eq!(own("{}").own, None);
    }

    /// No file, however broken, may stop CountLet from starting or give values it cannot use.
    #[test]
    fn a_thousand_broken_files_load_safely() {
        let good = serde_json::to_string(&Settings { position: Some((5, 5)), ..Default::default() }).unwrap();
        let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next = |n: usize| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x % n as u64) as usize
        };
        for round in 0..1000 {
            let mut bytes = good.clone().into_bytes();
            for _ in 0..=next(4) {
                let at = next(bytes.len());
                match round % 4 {
                    0 => bytes[at] = next(256) as u8,
                    1 => bytes.truncate(at.max(1)),
                    2 => bytes.insert(at, b"-9{}[],\":"[next(9)]),
                    _ => {
                        bytes.remove(at);
                    }
                }
            }
            let s = Settings::parse(&bytes).unwrap_or_default();
            let text = String::from_utf8_lossy(&bytes);
            assert!((1..=MAX_DURATION_SECS).contains(&s.duration_secs), "{text}");
            assert!((1..=MAX_ALERT_SECS).contains(&s.alert_secs), "{text}");
            assert!(s.position.is_none_or(|(x, y)| x.abs() <= MAX_PLACE && y.abs() <= MAX_PLACE), "{text}");
            assert!((1..=MAX_AWAY_MINS).contains(&s.usage.away_mins), "{text}");
            assert!(s.usage.keep == s.usage.keep.repaired(), "{text}");
            assert_eq!(s.shortcuts.len(), Command::ALL.len(), "{text}");
            assert!(s.shortcuts.values().flatten().all(Hotkey::is_allowed), "{text}");
        }
    }

    #[test]
    fn unusable_shortcuts_in_the_file_are_replaced() {
        let key =
            |ctrl, shift, key| format!(r#"{{"ctrl":{ctrl},"alt":false,"shift":{shift},"win":false,"key":{key}}}"#);
        // A plain letter, Shift with a letter, and a lock key would each spoil normal typing.
        for bad in [key(false, false, 0x41), key(false, true, 0x41), key(true, false, 0x14), key(true, false, 0)] {
            let json = format!(r#"{{"shortcuts":{{"Stop":{bad}}}}}"#);
            let (s, _) = Settings::load(&file("bad-key", Some(&json)));
            assert_eq!(s.shortcuts, Settings::default().shortcuts, "{bad}");
        }
        // The same shortcut twice: the first keeps it.
        let good = key(true, false, 0x41);
        let json = format!(r#"{{"shortcuts":{{"StartPause":{good},"Stop":{good}}}}}"#);
        let (s, _) = Settings::load(&file("twice", Some(&json)));
        assert!(s.shortcuts[&Command::StartPause].is_some());
        assert_eq!(s.shortcuts[&Command::Stop], None);
    }

    #[test]
    fn parts() {
        for ((h, m, s), want) in [
            ((0, 0, 0), 1),
            ((0, 25, 0), 1500),
            ((99, 59, 59), 359_999),
            ((0, 90, 0), 5400),
            ((4_000_000, 0, 0), 359_999),
        ] {
            assert_eq!(duration_from_parts(h, m, s), want);
        }
    }

    #[test]
    fn recording_a_shortcut() {
        let key = |ctrl, key| Hotkey { ctrl, alt: false, shift: false, win: false, key };
        let try_it = Recorded::of;
        for held in [0x10, 0x11, 0x12, 0x5B, 0x5C] {
            assert_eq!(try_it(key(true, held)), Recorded::Waiting);
        }
        assert_eq!(try_it(key(false, 0x1B)), Recorded::Cancel);
        assert_eq!(try_it(key(false, 0x08)), Recorded::Clear);
        assert_eq!(try_it(key(false, 0x41)), Recorded::Refuse("Add Ctrl, Alt or Win".into()));
        assert_eq!(try_it(key(true, 0x14)), Recorded::Refuse("This key can't be used".into()));
        assert_eq!(try_it(key(true, 0x41)), Recorded::Accept(key(true, 0x41)));
        let own = Command::StartPause.default_key().unwrap();
        assert_eq!(try_it(own), Recorded::Accept(own));
    }
}
