//! When a health reminder is due. Everything comes in as numbers, so nothing here needs Windows.

use crate::{
    ahead::Ahead,
    alerts::Alert,
    breaks::{Breaks, When},
    browser::{exactness, is_within, placed},
    call::CallNotice,
    nights::Schedule,
    note::Brief,
    settings::{HealthSettings, Limit},
    status::clock_text,
};
use std::collections::{HashMap, HashSet};

const SECOND: i64 = 1000;
const MINUTE: i64 = 60 * SECOND;
const DAY: i64 = 24 * 60 * MINUTE;
pub use crate::breaks::REST;
/// Between two notices.
const GAP: i64 = 5 * MINUTE;
/// Without input for this long, the user is at a good place to be told something.
const PAUSE: i64 = 5 * SECOND;
/// How long to look for such a place.
const PATIENCE: i64 = 3 * MINUTE;
/// A change of app is a pause for this long.
const SWITCHED: i64 = SECOND;
/// A window that comes up for a moment is no change of app yet.
const SETTLED: i64 = 700;
/// A call that begins has put a break off so long ago at most.
const JUST_NOW: i64 = 5 * SECOND;
/// How often to look whether the user may be disturbed again.
const HELD: i64 = MINUTE;
const MORE: i64 = 15 * MINUTE;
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
    /// With the part of it that the user has named, if one is shown.
    pub site: Option<String>,
}

impl Front {
    /// Whether a limit for this app or website counts now.
    pub(crate) fn is(&self, site: bool, name: &str) -> bool {
        if site { self.site.as_deref().is_some_and(|s| is_within(s, name)) } else { self.exe == name }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    Limit { site: bool, name: String, title: String, spent: i64 },
    /// Bedtime and wake time in minutes since midnight.
    Bedtime { bed: u16, wake: u16, late: bool },
    BedtimeSoon { bed: u16 },
    Break { used: i64 },
}

/// A limit that is reached, and whose app or website stays covered wherever it can be seen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cover {
    pub site: bool,
    pub name: String,
    pub title: String,
    pub spent: i64,
}

/// This is about to be covered, unless the user says no or leaves it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning {
    pub cover: Cover,
    /// On the clock of `Moment::up`.
    pub since: i64,
    pub long: i64,
}

/// What the user chose in a notice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    More { site: bool, name: String },
    /// Ask again in so many minutes.
    BreakLater(u8),
    /// The user has seen the break reminder or skips the break. The whole time begins again.
    BreakSeen,
    /// A whole break is over.
    BreakTaken,
    NotTonight,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Step {
    /// The seconds spent in the app in front today, at a step of the regular reminder.
    pub spent: Option<i64>,
    pub notice: Option<Notice>,
    /// They belong on the screen as long as they are given.
    pub covers: Vec<Cover>,
    /// It stands on the screen as long as it is given.
    pub warning: Option<Warning>,
    /// Only not now, because the user must not be disturbed.
    pub lifted: bool,
    /// What a call holds back.
    pub calls: Vec<CallNotice>,
    /// Look again after this many milliseconds.
    pub next: Option<i64>,
}

type Key = (bool, String, u16);

/// Something to say, and how long it may wait for a good moment.
struct Due {
    notice: Notice,
    patience: i64,
}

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
    /// The limits whose pause screen is up. It stays, whatever is in front.
    covered: HashSet<Key>,
    /// The limits that are about to be covered, and since when the user is warned.
    warned: HashMap<Key, i64>,
    breaks: Breaks,
    tonight: Tonight,
    due_since: Option<i64>,
    held: bool,
    /// A call goes on. What the user was told about it: that a break is due, and which limits are reached.
    in_call: bool,
    told_break: bool,
    told_limits: HashSet<Key>,
    /// When the user or a call last put off a break.
    put_off: Option<i64>,
    /// When it came, and whether it was about a break.
    last_notice: Option<(i64, bool)>,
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
        self.breaks.set((s.on && s.break_on).then_some(s.break_mins));
        if s.rest_mins != self.settings.rest_mins && self.breaks.is_begun() {
            self.breaks.begin_anew();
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
        self.covered.retain(|k| s.limits.iter().any(|l| key(l) == *k));
        self.settings = s;
    }

    /// The user has just turned the reminders on, so none is due at once.
    pub fn begin_breaks_anew(&mut self) {
        self.breaks.begin_anew();
    }

    /// What was spent today up to now, by lower-case names, and how long the user has been at it without a break.
    pub fn seed(&mut self, apps: HashMap<String, i64>, sites: HashMap<String, i64>, stretch: Option<i64>, up: i64) {
        (self.apps, self.sites) = (apps, sites);
        if let Some((_, since)) = &mut self.front {
            *since = up;
        }
        self.breaks.seed(stretch, up);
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
        let site = f.site.map(|s| placed(&s, &f.exe));
        let f = Front { exe: f.exe.to_lowercase(), site, ..f };
        if self.front.as_ref().is_some_and(|(old, _)| *old == f) {
            return;
        }
        self.breaks.here(up);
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
        // Nobody sees a warning now, so it begins again when somebody is back.
        self.warned.clear();
        if self.front.take().is_some() {
            self.breaks.away(up);
        }
    }

    fn total(&self, site: bool, name: &str, up: i64) -> i64 {
        let known = match site {
            true => self.sites.iter().filter(|(n, _)| is_within(n, name)).map(|(_, ms)| ms).sum(),
            false => self.apps.get(name).copied().unwrap_or(0),
        };
        let now = self.front.as_ref().filter(|(f, _)| f.counted && f.is(site, name));
        known + now.map_or(0, |(_, since)| (up - since).max(0))
    }

    /// Milliseconds spent today in what has this limit.
    pub fn spent(&self, l: &Limit, up: i64) -> i64 {
        self.total(l.site, &l.name, up)
    }

    /// The same, and where its limit is reached now. That is later when the user has asked for more time.
    pub fn bound(&self, l: &Limit, up: i64) -> (i64, i64) {
        let at = self.at(l);
        (self.spent(l, up), if at == i64::MAX { i64::from(l.mins) * MINUTE } else { at })
    }

    /// The app in front with its time in seconds and the step before now, if it has regular reminders.
    fn step(&mut self, up: i64) -> Option<(String, i64, i64)> {
        let s = &self.settings;
        let (f, _) = self.front.as_ref().filter(|(f, _)| s.on && s.regular_on && f.counted)?;
        if s.is_silent(false, &f.exe) || f.site.as_deref().is_some_and(|site| s.is_silent(true, site)) {
            return None;
        }
        let exe = f.exe.clone();
        let total = self.total(false, &exe, up);
        let reached = total / (i64::from(self.settings.regular_secs) * SECOND);
        let told = *self.steps.entry(exe.clone()).or_insert(reached);
        Some((exe, total, told))
    }

    /// Call it after every change, and again after the time it gives. `idle` is how long the user has not
    /// touched mouse or keyboard. `disturbed` is asked only when something is due. In a call nothing is ever covered,
    /// whatever the settings say, and no break begins.
    pub fn look(&mut self, m: Moment, idle: i64, in_call: bool, disturbed: impl FnOnce() -> bool) -> Step {
        let mut step = Step::default();
        if std::mem::replace(&mut self.in_call, in_call) != in_call {
            // One that the call has just put off was told already.
            self.told_break = in_call && self.put_off.is_some_and(|t| m.up - t < JUST_NOW);
            self.told_limits = std::mem::take(&mut self.covered);
            let front = self.told_limits.iter().find(|k| self.front.as_ref().is_some_and(|(f, _)| if k.0 { f.site.is_some() } else { f.exe.eq_ignore_ascii_case(&k.1) }));
            step.calls.extend(front.or(self.told_limits.iter().next()).map(|k| CallNotice::Opened { site: k.0 }));
        }
        let waits_for_call = in_call && self.settings.waits_for_calls();
        let mut asked = None;
        let mut disturb = Some(disturbed);
        let passes = self.settings.passes.clone();
        let mut held =
            |a: Alert| !passes.contains(&a) && (waits_for_call || *asked.get_or_insert_with(|| disturb.take().is_some_and(|f| f())));
        if in_call {
            self.warned.clear();
            self.limits_in_call(&m, &mut step);
        } else {
            self.pause(&m, &mut || held(Alert::Limit), &mut step);
        }
        step.lifted = !step.covers.is_empty() && held(Alert::Limit);
        let Some((front, _)) = &self.front else { return step };
        let is_covered = cover_of(&step.covers, &front.exe, front.site.as_deref()).is_some();
        if let Some((exe, total, told)) = self.step(m.up) {
            let each = i64::from(self.settings.regular_secs) * SECOND;
            let reached = total / each;
            if reached > told {
                self.steps.insert(exe, reached);
                // It only matters now, so it is not kept for later.
                step.spent = (!is_covered && !held(Alert::Spent)).then_some(reached * each / SECOND);
            }
            sooner(&mut step.next, (reached.max(told) + 1) * each - total);
        }
        let mut due = self.due(&m, &mut step.next);
        if in_call && due.iter().any(|d| matches!(d.notice, Notice::Break { .. })) {
            due.retain(|d| !matches!(d.notice, Notice::Break { .. }));
            sooner(&mut step.next, HELD);
            if !std::mem::replace(&mut self.told_break, true) {
                step.calls.push(CallNotice::BreakDue);
            }
        }
        if due.is_empty() {
            self.due_since = None;
            self.held = false;
            return step;
        }
        // One that must wait does not keep back another that may come.
        let may = due.iter().position(|d| !held(d.notice.alert()));
        let first = &due[may.unwrap_or(0)];
        let since = *self.due_since.get_or_insert(m.up);
        let is_break = matches!(first.notice, Notice::Break { .. });
        // Break reminders keep their own distance from each other.
        let last = self.last_notice.filter(|(_, was_break)| first.patience > 0 && !(is_break && *was_break));
        let gap = last.map_or(0, |(t, _)| t + GAP - m.up);
        if gap > 0 {
            sooner(&mut step.next, gap);
            return step;
        }
        if let Some(wait) = self.wait(since + first.patience, idle, m.up).filter(|_| first.patience > 0) {
            sooner(&mut step.next, wait);
        } else if may.is_none() {
            self.held = true;
            sooner(&mut step.next, HELD);
        } else {
            let all = std::mem::take(&mut self.held);
            self.said(&first.notice, m.up);
            due.iter().filter(|d| all && d.notice != first.notice && !held(d.notice.alert())).for_each(|d| self.left_out(&d.notice, m.up));
            self.last_notice = Some((m.up, is_break));
            self.due_since = None;
            step.notice = Some(first.notice.clone());
            // What comes after it has changed.
            step.next = Some(1);
        }
        step
    }

    /// What would be covered without the call is only said, once for each limit.
    fn limits_in_call(&mut self, m: &Moment, step: &mut Step) {
        let limits: Vec<_> = self.settings.limits.iter().filter(|l| self.settings.on && l.pause && !l.is_free(m.wall) && self.is_front(l)).cloned().collect();
        for l in limits {
            let left = self.at(&l) - self.spent(&l, m.up);
            if left > 0 {
                sooner(&mut step.next, left);
            } else if self.told_limits.insert(key(&l)) {
                step.calls.push(CallNotice::Limit { mins: l.mins });
            }
        }
    }

    /// How long to wait for a good moment, which must come before `last`.
    fn wait(&self, last: i64, idle: i64, up: i64) -> Option<i64> {
        let here = self.switched.map_or(i64::MAX, |t| up - t);
        if here < SETTLED {
            return Some(SETTLED - here);
        }
        let paused = idle >= PAUSE || here <= SETTLED + SWITCHED;
        (!paused && last > up).then(|| (PAUSE - idle).min(last - up))
    }

    /// When a limit is reached, in milliseconds of today's use.
    fn at(&self, l: &Limit) -> i64 {
        self.limits.get(&key(l)).copied().unwrap_or(i64::from(l.mins) * MINUTE)
    }

    /// The limits whose pause screens belong on the screen, also while another app is in front, and the one whose
    /// screen is about to come.
    fn pause(&mut self, m: &Moment, held: &mut impl FnMut() -> bool, step: &mut Step) {
        let next = &mut step.next;
        let mut warned = std::mem::take(&mut self.warned);
        let long = i64::from(self.settings.limit_warn_secs) * SECOND;
        let limits = self.settings.limits.clone();
        for l in limits.into_iter().filter(|l| self.settings.on && l.pause && !l.is_free(m.wall)) {
            let spent = self.spent(&l, m.up);
            let left = self.at(&l) - spent;
            if left > 0 {
                if self.is_front(&l) {
                    sooner(next, left);
                }
                continue;
            }
            let key = key(&l);
            let cover = Cover { site: l.site, name: l.name.clone(), title: l.title.clone(), spent };
            if !self.covered.contains(&key) {
                if !self.is_front(&l) {
                    continue;
                }
                let here = self.switched.map_or(i64::MAX, |t| m.up - t);
                let wait = if here < SETTLED { Some(SETTLED - here) } else { held().then_some(HELD) };
                if let Some(wait) = wait {
                    sooner(next, wait);
                    continue;
                }
                let since = warned.remove(&key).unwrap_or(m.up);
                let left = since + long - m.up;
                if left > 0 {
                    self.warned.insert(key, since);
                    sooner(next, left);
                    step.warning.get_or_insert(Warning { cover, since, long });
                    continue;
                }
                self.covered.insert(key);
            }
            // Also while it is up, because a call may begin.
            sooner(next, HELD);
            step.covers.push(cover);
        }
    }

    fn is_front(&self, l: &Limit) -> bool {
        self.front.as_ref().is_some_and(|(f, _)| f.counted && f.is(l.site, &l.name))
    }

    /// Everything that is due, the most important first. The rest tells when to look again.
    fn due(&mut self, m: &Moment, next: &mut Option<i64>) -> Vec<Due> {
        let mut due = Vec::new();
        let calm = |notice| Due { notice, patience: PATIENCE };
        let s = &self.settings;
        for l in s.limits.iter().filter(|l| s.on && !s.no_limit_notices && !l.pause && !l.is_free(m.wall) && !s.is_silent(l.site, &l.name)) {
            let at = self.at(l);
            let spent = self.spent(l, m.up);
            if spent >= at {
                due.push(calm(Notice::Limit { site: l.site, name: l.name.clone(), title: l.title.clone(), spent }));
            } else if at < i64::MAX && self.is_front(l) {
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
                    due.push(calm(Notice::BedtimeSoon { bed: plan.bed }));
                }
                if s.sleep.notify {
                    sooner(next, EARLY - into);
                }
            } else if s.sleep.notify && !t.off {
                match t.told.map_or(0, |t| t + NIGHTLY - m.up) {
                    wait if wait > 0 => sooner(next, wait),
                    _ => due.push(calm(Notice::Bedtime { bed: plan.bed, wake: plan.wake, late: into - EARLY > LATE })),
                }
            }
        }
        match self.breaks.when(m.up) {
            When::Never => {}
            When::In(left) => sooner(next, left),
            When::Now { used, patience } => due.push(Due { notice: Notice::Break { used }, patience }),
        }
        due
    }

    fn said(&mut self, n: &Notice, up: i64) {
        match n {
            Notice::Limit { site, name, .. } => self.move_limit(*site, name, i64::MAX),
            Notice::Bedtime { .. } => self.tonight.told = Some(up),
            Notice::BedtimeSoon { .. } => self.tonight.soon = true,
            Notice::Break { .. } => self.breaks.shown(up),
        }
    }

    /// Something more important was said instead.
    fn left_out(&mut self, n: &Notice, up: i64) {
        match n {
            Notice::Break { .. } => self.breaks.seen(up),
            _ => self.said(n, up),
        }
    }

    fn move_limit(&mut self, site: bool, name: &str, at: i64) {
        for l in self.settings.limits.iter().filter(|l| l.site == site && l.name == name) {
            self.limits.insert(key(l), at);
            self.covered.remove(&key(l));
        }
    }

    /// In so many milliseconds the next break reminder is due, if nothing comes between.
    pub fn next_break(&mut self, up: i64) -> Option<i64> {
        match self.breaks.when(up) {
            When::In(ms) if self.front.is_some() => Some(ms),
            _ => None,
        }
    }

    /// How long it is until each reminder that repeats, for whoever wants to see it coming.
    pub fn ahead(&mut self, up: i64) -> Ahead {
        let each = i64::from(self.settings.regular_secs) * SECOND;
        let regular = self.step(up).map(|(_, total, told)| ((total / each).max(told) + 1) * each - total);
        let rest = match self.breaks.when(up) {
            _ if self.front.is_none() => None,
            When::Never => None,
            When::In(ms) => Some(ms),
            // It only waits for a good moment.
            When::Now { .. } => Some(0),
        };
        Ahead { regular, rest }
    }

    pub fn reply(&mut self, r: &Reply, up: i64) {
        match r {
            Reply::More { site, name } => self.move_limit(*site, name, self.total(*site, name, up) + MORE),
            Reply::BreakLater(mins) => {
                self.breaks.later(*mins, up);
                // The user knows already that it waits for the call.
                self.told_break |= self.in_call;
                self.put_off = Some(up);
            }
            Reply::BreakSeen => self.breaks.seen(up),
            Reply::BreakTaken => {
                self.breaks.taken(up);
                if self.front.is_none() {
                    // Who stays away after it is not at the computer yet.
                    self.breaks.away(up);
                }
            }
            Reply::NotTonight => self.tonight.off = true,
        }
    }
}

/// The pause screen for a window with this app and website. That of the app is the larger one, so it comes first,
/// and among websites the one that covers most.
pub fn cover_of<'a>(covers: &'a [Cover], exe: &str, site: Option<&str>) -> Option<&'a Cover> {
    let app = covers.iter().find(|c| !c.site && c.name.eq_ignore_ascii_case(exe));
    let site = site.map(|s| placed(s, exe));
    let sites = covers.iter().filter(|c| c.site && site.as_deref().is_some_and(|s| is_within(s, &c.name)));
    app.or_else(|| sites.min_by_key(|c| (exactness(&c.name), &c.name)))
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

/// "1 h 8 min 30 s", for a small pill.
pub fn spent_text(secs: i64) -> String {
    let part = |n: i64, unit: &str| (n > 0).then(|| format!("{n} {unit}"));
    let all = [part(secs / 3600, "h"), part(secs / 60 % 60, "min"), part(secs % 60, "s")];
    all.into_iter().flatten().collect::<Vec<_>>().join(" ")
}

/// Without the seconds.
pub fn about(ms: i64) -> String {
    in_words((ms / MINUTE).max(1) * 60)
}

/// The button that begins the whole time until the next break again.
pub const SKIP: &str = "Skip";

/// "In 10 minutes", on the button that puts a break off.
pub fn in_minutes(mins: u8) -> String {
    format!("In {}", in_words(i64::from(mins) * 60))
}

/// "11:30 PM" for minutes since midnight.
pub fn minute_text(minute: u16) -> String {
    clock_text(u64::from(minute) * 60)
}

impl Notice {
    pub fn alert(&self) -> Alert {
        match self {
            Notice::Limit { .. } => Alert::Limit,
            Notice::Bedtime { .. } | Notice::BedtimeSoon { .. } => Alert::Bedtime,
            Notice::Break { .. } => Alert::Break,
        }
    }

    /// The other one, and the main one. An empty one is left out. A break comes back `later`, in minutes.
    pub fn buttons(&self, later: u8) -> [String; 2] {
        match self {
            Notice::Limit { .. } => ["Unlimited for today".into(), "15 more minutes".into()],
            Notice::Break { .. } => [in_minutes(later), "Start break".into()],
            Notice::Bedtime { .. } | Notice::BedtimeSoon { .. } => ["Not tonight".into(), "OK".into()],
        }
    }

    /// A third one, or nothing.
    pub fn third(&self) -> &'static str {
        if matches!(self, Notice::Break { .. }) { SKIP } else { "" }
    }

    /// For TickLet and the small pill.
    pub fn brief(&self, secs_of_day: u32) -> Brief {
        let of = |line: String, more: String| Brief::new(self.alert(), line, more);
        let short = |ms: i64| spent_text((ms / MINUTE).max(1) * 60);
        match self {
            Notice::Limit { title, spent, .. } => of("Time limit reached".into(), format!("{} today · {title}", short(*spent))),
            Notice::Break { used } => of("Time for a break?".into(), format!("{} at the computer", short(*used))),
            Notice::BedtimeSoon { bed } => of(format!("Bedtime at {}", minute_text(*bed)), "Time to finish up".into()).good(),
            Notice::Bedtime { wake, late: false, .. } => of("It is your bedtime".into(), format!("Wake up at {}", minute_text(*wake))),
            Notice::Bedtime { bed, late: true, .. } => {
                of(format!("It is {}", clock_text(secs_of_day.into())), format!("Your bedtime was {}", minute_text(*bed)))
            }
        }
    }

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
