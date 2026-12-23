//! When a health reminder is due. Everything comes in as numbers, so nothing here needs Windows.

use crate::{
    nights::Schedule,
    settings::{HealthSettings, Limit},
    status::clock_text,
};
use std::collections::{HashMap, HashSet};

const SECOND: i64 = 1000;
const MINUTE: i64 = 60 * SECOND;
const DAY: i64 = 24 * 60 * MINUTE;
/// So long away from the computer is a break.
pub const REST: i64 = 5 * MINUTE;
/// Between two notices.
const GAP: i64 = 5 * MINUTE;
/// Without input for this long, the user is at a good place to be told something.
const PAUSE: i64 = 5 * SECOND;
const PATIENCE: i64 = 3 * MINUTE;
/// A change of app is a pause for this long.
const SWITCHED: i64 = SECOND;
/// A window that comes up for a moment is no change of app yet.
const SETTLED: i64 = 700;
/// How often to look whether the user may be disturbed again.
const HELD: i64 = MINUTE;
const MORE: i64 = 15 * MINUTE;
const LATER: i64 = 10 * MINUTE;
const NIGHTLY: i64 = 30 * MINUTE;
/// This long before bedtime comes the early reminder.
const EARLY: i64 = 30 * MINUTE;
/// After this, "your bedtime" is no longer now.
const LATE: i64 = 10 * MINUTE;

/// One moment on the clocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moment {
    /// Milliseconds since Windows started. Only goes forward.
    pub up: i64,
    /// UTC in milliseconds.
    pub wall: i64,
    /// Milliseconds since midnight here.
    pub of_day: i64,
}

/// What the user has in front of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Front {
    pub exe: String,
    /// Not for an app that the user excluded. Its time only counts as time at the computer.
    pub counted: bool,
    pub site: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    Limit { site: bool, name: String, title: String, spent: i64 },
    /// Bedtime and wake time in minutes since midnight.
    Bedtime { bed: u16, wake: u16, late: bool },
    BedtimeSoon { bed: u16 },
    Break { used: i64 },
}

/// A limit whose app or website is to be covered now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cover {
    pub site: bool,
    pub name: String,
    pub title: String,
    pub spent: i64,
}

/// What the user chose in a notice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    More { site: bool, name: String },
    BreakLater,
    NotTonight,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Step {
    /// The seconds spent in the app in front today, at a step of the regular reminder.
    pub spent: Option<i64>,
    pub notice: Option<Notice>,
    /// Belongs on the screen as long as it is given.
    pub cover: Option<Cover>,
    /// Look again after this many milliseconds.
    pub next: Option<i64>,
}

type Key = (bool, String, u16);

#[derive(Default)]
struct Tonight {
    soon: bool,
    /// When the last bedtime notice came.
    told: Option<i64>,
    off: bool,
}

#[derive(Default)]
pub struct Care {
    settings: HealthSettings,
    apps: HashMap<String, i64>,
    sites: HashMap<String, i64>,
    /// What is in front, and since when it is not in the totals yet.
    front: Option<(Front, i64)>,
    switched: Option<i64>,
    /// The step of the regular reminder that each app has reached.
    steps: HashMap<String, i64>,
    /// When a limit is said next, if that is not simply at the limit.
    limits: HashMap<Key, i64>,
    /// The limits whose pause screen was up already. It comes back without waiting for a pause.
    covered: HashSet<Key>,
    /// The limit that waits for its pause screen, and since when.
    to_cover: Option<(Key, i64)>,
    /// The start of the time without a break.
    begun: Option<i64>,
    /// When the user was last there, while they are away.
    left: Option<i64>,
    /// The length at which the next break is due, if it is not the usual one.
    next_break: Option<i64>,
    tonight: Tonight,
    due_since: Option<i64>,
    held: bool,
    last_notice: Option<i64>,
}

fn sooner(next: &mut Option<i64>, ms: i64) {
    *next = Some(next.map_or(ms, |n| n.min(ms)).max(1));
}

impl Care {
    pub fn settings(&self) -> &HealthSettings {
        &self.settings
    }

    pub fn set(&mut self, s: HealthSettings) {
        if s.regular_secs != self.settings.regular_secs || s.regular_on != self.settings.regular_on {
            self.steps.clear();
        }
        if s.break_mins != self.settings.break_mins || s.break_on != self.settings.break_on {
            self.next_break = None;
        }
        if s.sleep != self.settings.sleep {
            self.tonight = Tonight::default();
        }
        // The same limit handled in another way, or restored, starts again.
        let old = &self.settings.limits;
        let same = |l: &Limit| old.iter().find(|o| key(o) == key(l)).is_none_or(|o| (o.pause, o.free_until) == (l.pause, l.free_until));
        for l in s.limits.iter().filter(|l| !same(l)) {
            self.limits.remove(&key(l));
            self.covered.remove(&key(l));
        }
        self.settings = s;
    }

    /// What was spent today up to now, by lower-case names, and how long the user has been at it without a break.
    pub fn seed(&mut self, apps: HashMap<String, i64>, sites: HashMap<String, i64>, stretch: Option<i64>, up: i64) {
        (self.apps, self.sites) = (apps, sites);
        if let Some((_, since)) = &mut self.front {
            *since = up;
        }
        if self.begun.is_none() {
            self.begun = stretch.map(|ms| up - ms);
        }
    }

    pub fn new_day(&mut self) {
        self.steps.clear();
        self.limits.clear();
        self.covered.clear();
    }

    fn credit(&mut self, up: i64) {
        let Some((f, since)) = &mut self.front else { return };
        let ms = (up - *since).max(0);
        *since = up;
        if f.counted {
            *self.apps.entry(f.exe.clone()).or_default() += ms;
            if let Some(site) = &f.site {
                *self.sites.entry(site.clone()).or_default() += ms;
            }
        }
    }

    pub fn front(&mut self, f: Front, up: i64) {
        let f = Front { exe: f.exe.to_lowercase(), ..f };
        if self.front.as_ref().is_some_and(|(old, _)| *old == f) {
            return;
        }
        if self.left.take().is_some_and(|t| up - t >= REST) {
            self.begun = None;
            self.next_break = None;
        }
        self.begun.get_or_insert(up);
        self.credit(up);
        if self.front.as_ref().is_none_or(|(old, _)| old.exe != f.exe) {
            self.switched = Some(up);
        }
        self.front = Some((f, up));
        self.step(up);
    }

    /// Nobody is there since `up`, which may lie in the past.
    pub fn stop(&mut self, up: i64) {
        self.credit(up);
        if self.front.take().is_some() {
            self.left = Some(up);
        }
    }

    fn total(&self, site: bool, name: &str, up: i64) -> i64 {
        let known = if site { &self.sites } else { &self.apps }.get(name).copied().unwrap_or(0);
        let now = self.front.as_ref().filter(|(f, _)| f.counted && self.is_front(f, site, name));
        known + now.map_or(0, |(_, since)| (up - since).max(0))
    }

    fn is_front(&self, f: &Front, site: bool, name: &str) -> bool {
        if site { f.site.as_deref() == Some(name) } else { f.exe == name }
    }

    /// Milliseconds spent today in what has this limit.
    pub fn spent(&self, l: &Limit, up: i64) -> i64 {
        self.total(l.site, &l.name, up)
    }

    /// The app in front with its time in seconds and the step before now, if it has regular reminders.
    fn step(&mut self, up: i64) -> Option<(String, i64, i64)> {
        let s = &self.settings;
        let (f, _) = self.front.as_ref().filter(|(f, _)| s.on && s.regular_on && f.counted)?;
        if s.regular_except.matches(&f.exe) {
            return None;
        }
        let exe = f.exe.clone();
        let total = self.total(false, &exe, up);
        let reached = total / (i64::from(self.settings.regular_secs) * SECOND);
        let told = *self.steps.entry(exe.clone()).or_insert(reached);
        Some((exe, total, told))
    }

    /// Call it after every change, and again after the time it gives. `idle` is how long the user has not
    /// touched mouse or keyboard. `disturbed` is asked only when something is due.
    pub fn look(&mut self, m: Moment, idle: i64, disturbed: impl FnOnce() -> bool) -> Step {
        let mut step = Step::default();
        if self.front.is_none() {
            return step;
        }
        let mut asked = None;
        let mut disturb = Some(disturbed);
        let mut held = || *asked.get_or_insert_with(|| disturb.take().is_some_and(|f| f()));
        step.cover = self.cover(&m, idle, &mut held, &mut step.next);
        if let Some((exe, total, told)) = self.step(m.up) {
            let each = i64::from(self.settings.regular_secs) * SECOND;
            let reached = total / each;
            if reached > told {
                self.steps.insert(exe, reached);
                // It only matters now, so it is not kept for later.
                step.spent = (step.cover.is_none() && !held()).then_some(reached * each / SECOND);
            }
            sooner(&mut step.next, (reached.max(told) + 1) * each - total);
        }
        let due = self.due(&m, &mut step.next);
        let Some(first) = due.first().cloned() else {
            self.due_since = None;
            self.held = false;
            return step;
        };
        let since = *self.due_since.get_or_insert(m.up);
        let gap = self.last_notice.map_or(0, |t| t + GAP - m.up);
        if gap > 0 {
            sooner(&mut step.next, gap);
            return step;
        }
        if let Some(wait) = self.wait(since, idle, m.up) {
            sooner(&mut step.next, wait);
        } else if held() {
            self.held = true;
            sooner(&mut step.next, HELD);
        } else {
            let all = std::mem::take(&mut self.held);
            due.iter().take(if all { due.len() } else { 1 }).for_each(|n| self.said(n, m.up));
            self.last_notice = Some(m.up);
            self.due_since = None;
            step.notice = Some(first);
            // What comes after it has changed.
            step.next = Some(1);
        }
        step
    }

    /// Everything that is due, the most important first. The rest tells when to look again.
    /// How long to wait for a good moment for what is due since then.
    fn wait(&self, since: i64, idle: i64, up: i64) -> Option<i64> {
        let here = self.switched.map_or(i64::MAX, |t| up - t);
        if here < SETTLED {
            return Some(SETTLED - here);
        }
        let paused = idle >= PAUSE || here <= SETTLED + SWITCHED;
        let patience = since + PATIENCE - up;
        (!paused && patience > 0).then(|| (PAUSE - idle).min(patience))
    }

    /// When a limit is reached, in milliseconds of today's use.
    fn at(&self, l: &Limit) -> i64 {
        self.limits.get(&key(l)).copied().unwrap_or(i64::from(l.mins) * MINUTE)
    }

    /// The limit in front whose pause screen belongs on the screen now.
    fn cover(&mut self, m: &Moment, idle: i64, held: &mut impl FnMut() -> bool, next: &mut Option<i64>) -> Option<Cover> {
        let mut reached = None;
        if let Some((f, _)) = self.front.as_ref().filter(|(f, _)| self.settings.on && f.counted) {
            let here = |l: &&Limit| l.pause && !l.is_free(m.wall) && self.is_front(f, l.site, &l.name);
            for l in self.settings.limits.iter().filter(here) {
                match self.at(l) - self.spent(l, m.up) {
                    left if left > 0 => sooner(next, left),
                    _ => reached = reached.or(Some(l)),
                }
            }
        }
        let Some(l) = reached.cloned() else {
            self.to_cover = None;
            return None;
        };
        let key = key(&l);
        if !self.covered.contains(&key) {
            let since = self.to_cover.take().filter(|(k, _)| *k == key).map_or(m.up, |(_, t)| t);
            self.to_cover = Some((key.clone(), since));
            if let Some(wait) = self.wait(since, idle, m.up) {
                sooner(next, wait);
                return None;
            }
        }
        // Also while it is up, because a call may begin.
        sooner(next, HELD);
        if held() {
            return None;
        }
        self.covered.insert(key);
        self.to_cover = None;
        let spent = self.spent(&l, m.up);
        Some(Cover { site: l.site, name: l.name, title: l.title, spent })
    }

    fn due(&mut self, m: &Moment, next: &mut Option<i64>) -> Vec<Notice> {
        let mut due = Vec::new();
        let s = &self.settings;
        for l in s.limits.iter().filter(|l| s.on && !l.pause && !l.is_free(m.wall)) {
            let at = self.at(l);
            let spent = self.spent(l, m.up);
            if spent >= at {
                due.push(Notice::Limit { site: l.site, name: l.name.clone(), title: l.title.clone(), spent });
            } else if at < i64::MAX && self.front.as_ref().is_some_and(|(f, _)| f.counted && self.is_front(f, l.site, &l.name)) {
                sooner(next, at - spent);
            }
        }
        if s.sleep.on {
            let plan: Schedule = s.sleep.schedule();
            let (bed, length) = (i64::from(plan.bed) * MINUTE, i64::from(plan.length()) * MINUTE);
            let into = (m.of_day - (bed - EARLY)).rem_euclid(DAY);
            let t = &mut self.tonight;
            if into >= EARLY + length {
                *t = Tonight::default();
                if s.sleep.before || s.sleep.notify {
                    sooner(next, DAY - into + if s.sleep.before { 0 } else { EARLY });
                }
            } else if into < EARLY {
                if s.sleep.before && !t.soon {
                    due.push(Notice::BedtimeSoon { bed: plan.bed });
                }
                if s.sleep.notify {
                    sooner(next, EARLY - into);
                }
            } else if s.sleep.notify && !t.off {
                match t.told.map_or(0, |t| t + NIGHTLY - m.up) {
                    wait if wait > 0 => sooner(next, wait),
                    _ => due.push(Notice::Bedtime { bed: plan.bed, wake: plan.wake, late: into - EARLY > LATE }),
                }
            }
        }
        if s.on && s.break_on {
            let used = self.begun.map_or(0, |t| m.up - t);
            match self.next_break.unwrap_or(i64::from(s.break_mins) * MINUTE) - used {
                left if left > 0 => sooner(next, left),
                _ => due.push(Notice::Break { used }),
            }
        }
        due
    }

    fn said(&mut self, n: &Notice, up: i64) {
        match n {
            Notice::Limit { site, name, .. } => self.move_limit(*site, name, i64::MAX),
            Notice::Bedtime { .. } => self.tonight.told = Some(up),
            Notice::BedtimeSoon { .. } => self.tonight.soon = true,
            Notice::Break { used } => self.next_break = Some(used + i64::from(self.settings.break_mins) * MINUTE),
        }
    }

    fn move_limit(&mut self, site: bool, name: &str, at: i64) {
        for l in self.settings.limits.iter().filter(|l| l.site == site && l.name == name) {
            self.limits.insert(key(l), at);
            self.covered.remove(&key(l));
        }
    }

    pub fn reply(&mut self, r: &Reply, up: i64) {
        match r {
            Reply::More { site, name } => self.move_limit(*site, name, self.total(*site, name, up) + MORE),
            Reply::BreakLater => self.next_break = Some(self.begun.map_or(0, |t| up - t) + LATER),
            Reply::NotTonight => self.tonight.off = true,
        }
    }
}

/// A changed limit is a new one.
fn key(l: &Limit) -> Key {
    (l.site, l.name.clone(), l.mins)
}

/// "1 hour 20 minutes".
pub fn in_words(secs: i64) -> String {
    let part = |n: i64, unit: &str| (n > 0).then(|| format!("{n} {unit}{}", if n == 1 { "" } else { "s" }));
    let all = [part(secs / 3600, "hour"), part(secs / 60 % 60, "minute"), part(secs % 60, "second")];
    all.into_iter().flatten().collect::<Vec<_>>().join(" ")
}

/// Without the seconds.
pub fn about(ms: i64) -> String {
    in_words((ms / MINUTE).max(1) * 60)
}

/// "11:30 PM" for minutes since midnight.
pub fn minute_text(minute: u16) -> String {
    clock_text(u64::from(minute) * 60)
}

impl Notice {
    /// The title and the text below it.
    pub fn texts(&self, secs_of_day: u32) -> [String; 2] {
        match self {
            Notice::Limit { title, spent, .. } => {
                ["Time limit reached".into(), format!("You have used {title} for {} today.", about(*spent))]
            }
            Notice::Break { used } => {
                ["Time for a short break?".into(), format!("You have used the computer for {}.", about(*used))]
            }
            Notice::BedtimeSoon { bed } => {
                [format!("Your bedtime is {}", minute_text(*bed)), "There is time to finish what you are doing.".into()]
            }
            Notice::Bedtime { bed, wake, late: false } => {
                let wake = format!("You planned to wake up at {}.", minute_text(*wake));
                [format!("It is {}, your bedtime", minute_text(*bed)), wake]
            }
            Notice::Bedtime { bed, wake, late: true } => {
                let plan = format!("Your bedtime was {}. You planned to wake up at {}.", minute_text(*bed), minute_text(*wake));
                [format!("It is {}", clock_text(secs_of_day.into())), plan]
            }
        }
    }
}

#[cfg(test)]
#[path = "care_tests.rs"]
mod tests;
