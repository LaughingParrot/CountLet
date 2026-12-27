//! Limits, breaks, reminders and sleep.

use super::{calls::CallSettings, pause::Pause};
use crate::{alerts::Alert, nights::Schedule, rules::{self, Kind, Rules}};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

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
    pub const MINS: std::ops::RangeInclusive<u16> = 1..=24 * 60;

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

/// Where alerts are held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quiet {
    Off,
    /// While a chosen app, a game, a call or something in full screen is in front.
    Places,
    Everywhere,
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
    /// Apps without any alerts of their own: how long they were used, and that a limit is reached.
    #[serde(deserialize_with = "rules::read_apps", serialize_with = "rules::write")]
    pub regular_except: Rules,
    /// Websites without any alerts of their own.
    #[serde(deserialize_with = "rules::read_sites", serialize_with = "rules::write")]
    pub own_off_sites: Rules,
    pub limits: Vec<Limit>,
    /// Do not disturb on the whole computer.
    pub paused_until: Option<Pause>,
    /// Usage tracking is off as well while that lasts.
    pub stops_tracking: bool,
    /// But the user has turned it on again meanwhile.
    pub tracks_anyway: bool,
    /// Do not disturb in the places below. Without this, none of them counts.
    pub quiet_on: bool,
    pub quiet_in_full: bool,
    pub quiet_in_calls: bool,
    pub calls: CallSettings,
    /// Nothing is said while one of these is in front.
    #[serde(deserialize_with = "rules::read_apps", serialize_with = "rules::write")]
    pub quiet_apps: Rules,
    pub quiet_in_games: bool,
    /// What looks like a game to CountLet, but is none to the user. File names in lower case.
    pub not_games: BTreeSet<String>,
    pub sleep: SleepSettings,
    /// How long a break lasts.
    pub rest_mins: u8,
    /// Minutes until a break comes back that the user has put off.
    pub rest_later_mins: u8,
    /// A break covers all screens and pauses what plays.
    pub rest_covers: bool,
    /// A break begins by itself, after a countdown.
    pub rest_alone: bool,
    /// How long that countdown is.
    pub rest_notice_secs: u16,
    /// The same before an app or website is paused.
    pub limit_warn_secs: u16,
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
            own_off_sites: Rules::new(Kind::Sites, ""),
            limits: Vec::new(),
            paused_until: None,
            stops_tracking: false,
            tracks_anyway: false,
            quiet_on: true,
            quiet_in_full: true,
            quiet_in_calls: true,
            calls: CallSettings::default(),
            quiet_apps: Rules::new(Kind::Apps, ""),
            quiet_in_games: true,
            not_games: BTreeSet::new(),
            sleep: SleepSettings::default(),
            rest_mins: 5,
            rest_later_mins: 10,
            rest_covers: true,
            rest_alone: false,
            rest_notice_secs: 10,
            limit_warn_secs: 10,
            passes: BTreeSet::new(),
            no_limit_notices: false,
        }
    }
}

impl HealthSettings {
    /// A break covers the screens without being asked for.
    pub fn starts_alone(&self) -> bool {
        self.rest_covers && self.rest_alone
    }

    pub const REGULAR: std::ops::RangeInclusive<u32> = 5..=12 * 3600;
    /// Minutes.
    pub const BREAK: std::ops::RangeInclusive<u16> = 1..=12 * 60;
    pub const MOST_LIMITS: usize = 50;
    pub const REST: std::ops::RangeInclusive<u8> = 1..=60;
    pub const LATER: std::ops::RangeInclusive<u8> = 1..=120;
    pub const NOTICE: std::ops::RangeInclusive<u16> = 5..=5 * 60;

    /// Whether the usage thread has anything to watch for.
    pub fn is_active(&self) -> bool {
        self.on || self.sleep.on
    }

    pub fn is_paused(&self, wall: i64) -> bool {
        self.paused_until.is_some_and(|p| p.lasts(wall))
    }

    /// Do not disturb on the whole computer for so long, or no longer.
    pub fn pause(&mut self, p: Option<Pause>) {
        (self.paused_until, self.tracks_anyway) = (p, false);
    }

    pub fn quiet(&self, wall: i64) -> Quiet {
        match self.quiet_on {
            _ if self.is_paused(wall) => Quiet::Everywhere,
            true => Quiet::Places,
            false => Quiet::Off,
        }
    }

    /// Reminders wait for the end of a call. That nothing covers one holds always, whatever this says.
    pub fn waits_for_calls(&self) -> bool {
        self.quiet_on && self.quiet_in_calls
    }

    /// This app or website has no alerts of its own.
    pub fn is_silent(&self, site: bool, name: &str) -> bool {
        if site { self.own_off_sites.matches(name) } else { self.regular_except.matches(name) }
    }

    /// One limit for each app or website.
    pub fn set_limit(&mut self, l: Limit) {
        match self.limits.iter().position(|old| old.site == l.site && old.name == l.name) {
            Some(i) => self.limits[i] = l,
            None if self.limits.len() < Self::MOST_LIMITS => self.limits.push(l),
            None => {}
        }
    }

    pub(super) fn repair(&mut self) {
        self.break_mins = self.break_mins.clamp(*Self::BREAK.start(), *Self::BREAK.end());
        self.regular_secs = self.regular_secs.clamp(*Self::REGULAR.start(), *Self::REGULAR.end());
        self.rest_mins = self.rest_mins.clamp(*Self::REST.start(), *Self::REST.end());
        self.rest_later_mins = self.rest_later_mins.clamp(*Self::LATER.start(), *Self::LATER.end());
        self.rest_notice_secs = self.rest_notice_secs.clamp(*Self::NOTICE.start(), *Self::NOTICE.end());
        self.limit_warn_secs = self.limit_warn_secs.clamp(*Self::NOTICE.start(), *Self::NOTICE.end());
        for mut l in std::mem::take(&mut self.limits) {
            l.name = l.name.trim().to_lowercase();
            l.mins = l.mins.clamp(*Limit::MINS.start(), *Limit::MINS.end());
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
