//! A time in which the user wants to stay with a few apps and websites. Whoever leaves them for long is reminded.
//! Everything comes in as numbers, so nothing here needs Windows.

use crate::{alerts::Alert, care::Front, note::Brief, report::length};
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;

const SECOND: i64 = 1000;
const MINUTE: i64 = 60 * SECOND;
/// Back for less than this is only a look, and the time away goes on.
const BACK: i64 = 30 * SECOND;
/// How often to look whether the user may be disturbed again.
const HELD: i64 = MINUTE;

/// An app or website that belongs to a focus.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    pub site: bool,
    /// The file name of the app or the name of the website, in lower case.
    pub name: String,
    /// What the user reads.
    pub title: String,
}

/// What the user wants to focus on, saved under a name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FocusList {
    pub name: String,
    pub mins: u16,
    /// So long somewhere else before a reminder, and between two of them.
    pub away_secs: u32,
    pub targets: Vec<Target>,
}

impl Default for FocusList {
    fn default() -> Self {
        FocusList { name: "Target".into(), mins: 60, away_secs: 5 * 60, targets: Vec::new() }
    }
}

impl FocusList {
    pub const MINS: RangeInclusive<u16> = 1..=12 * 60;
    pub const AWAY: RangeInclusive<u32> = 10..=3600;
    pub const MOST_TARGETS: usize = 30;
    pub const LONGEST_NAME: usize = 30;

    /// One entry for each app or website.
    pub fn add(&mut self, t: Target) -> bool {
        let new = !self.targets.iter().any(|o| (o.site, &o.name) == (t.site, &t.name));
        let fits = new && self.targets.len() < Self::MOST_TARGETS;
        if fits {
            self.targets.push(t);
        }
        fits
    }

    fn repair(&mut self) {
        self.name = self.name.trim().chars().take(Self::LONGEST_NAME).collect();
        self.mins = self.mins.clamp(*Self::MINS.start(), *Self::MINS.end());
        self.away_secs = self.away_secs.clamp(*Self::AWAY.start(), *Self::AWAY.end());
        for mut t in std::mem::take(&mut self.targets) {
            t.name = t.name.trim().to_lowercase();
            if !t.name.is_empty() {
                self.add(t);
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FocusSettings {
    /// Never empty.
    pub lists: Vec<FocusList>,
    pub chosen: usize,
}

impl Default for FocusSettings {
    fn default() -> Self {
        FocusSettings { lists: vec![FocusList::default()], chosen: 0 }
    }
}

impl FocusSettings {
    pub const MOST_LISTS: usize = 12;

    pub fn list(&self) -> &FocusList {
        &self.lists[self.chosen]
    }

    pub fn list_mut(&mut self) -> &mut FocusList {
        &mut self.lists[self.chosen]
    }

    /// Adds a new list and chooses it.
    pub fn add(&mut self) -> bool {
        if self.lists.len() >= Self::MOST_LISTS {
            return false;
        }
        let free = |n: &usize| !self.lists.iter().any(|l| l.name == format!("Target {n}"));
        let name = (2..).find(free).map(|n| format!("Target {n}")).unwrap_or_default();
        self.lists.push(FocusList { name, ..Default::default() });
        self.chosen = self.lists.len() - 1;
        true
    }

    /// The last one is emptied instead.
    pub fn remove(&mut self) {
        self.lists.remove(self.chosen);
        self.repair();
    }

    pub fn repair(&mut self) {
        self.lists.truncate(Self::MOST_LISTS);
        if self.lists.is_empty() {
            self.lists.push(FocusList::default());
        }
        self.lists.iter_mut().for_each(FocusList::repair);
        for i in 0..self.lists.len() {
            if let Some(name) = renamed(&self.lists[i].name, i + 1) {
                self.lists[i].name = name;
            }
        }
        self.chosen = self.chosen.min(self.lists.len() - 1);
    }
}

/// A list without a name gets one. "Focus" and "Focus 2" were given by CountLet before it said "Target";
/// a name of the user stays.
fn renamed(name: &str, place: usize) -> Option<String> {
    match name.strip_prefix("Focus") {
        _ if name.is_empty() => Some(format!("Target {place}")),
        Some("") => Some("Target".into()),
        Some(n) if n.strip_prefix(' ').is_some_and(|n| n.parse::<u8>().is_ok()) => Some(format!("Target{n}")),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FocusNotice {
    /// So long elsewhere.
    Away { ms: i64 },
    /// So long with the targets, out of the whole time.
    Over { within: i64, whole: i64 },
}

/// "1 min 30 s" below an hour, where the seconds may matter.
fn spoken(ms: i64) -> String {
    match (ms / MINUTE, ms / SECOND % 60) {
        (m @ 1..60, s @ 1..) => format!("{m} min {s} s"),
        _ => length(ms),
    }
}

impl FocusNotice {
    pub fn texts(&self) -> [String; 2] {
        match self {
            FocusNotice::Away { ms } => {
                ["Back to your target?".into(), format!("You have been away from it for {}.", spoken(*ms))]
            }
            FocusNotice::Over { within, whole } => {
                ["Your target time is over".into(), format!("You stayed with it for {} of {}.", spoken(*within), length(*whole))]
            }
        }
    }

    /// The other one, and the main one. An empty one is left out.
    pub fn buttons(&self) -> [&'static str; 2] {
        match self {
            FocusNotice::Away { .. } => ["End target", "Back to target"],
            FocusNotice::Over { .. } => ["", "OK"],
        }
    }

    /// For TickLet and the small pill.
    pub fn brief(&self) -> Brief {
        let of = |line: &str, more: String| Brief::new(Alert::Focus, line, more);
        match self {
            FocusNotice::Away { ms } => of("Back to your target?", format!("Away for {}", spoken(*ms))),
            FocusNotice::Over { within, whole } => of("Target over", format!("{} of {}", spoken(*within), length(*whole))).good(),
        }
    }
}

/// How a focus is going.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Going {
    pub name: String,
    pub left: i64,
    pub within: i64,
    pub is_away: bool,
}

/// A focus that is running. Times are milliseconds on a clock that only goes forward.
#[derive(Debug)]
pub struct Focus {
    list: FocusList,
    begun: i64,
    /// Whether a target was in front at the last look, or nothing while nobody was there.
    on: Option<bool>,
    seen: i64,
    within: i64,
    /// Time elsewhere since the user was last back for good.
    away: i64,
    back: i64,
    /// The time away at which the next reminder comes.
    next: i64,
}

impl Focus {
    pub fn start(list: FocusList, up: i64) -> Focus {
        let next = i64::from(list.away_secs) * SECOND;
        Focus { list, begun: up, on: None, seen: up, within: 0, away: 0, back: 0, next }
    }

    fn whole(&self) -> i64 {
        i64::from(self.list.mins) * MINUTE
    }

    fn end(&self) -> i64 {
        self.begun + self.whole()
    }

    fn each(&self) -> i64 {
        i64::from(self.list.away_secs) * SECOND
    }

    pub fn is_target(&self, f: &Front) -> bool {
        self.list.targets.iter().any(|t| f.is(t.site, &t.name))
    }

    /// `front` is nothing while nobody is at the computer. That is neither with the targets nor away from them.
    pub fn front(&mut self, front: Option<&Front>, up: i64) {
        let new = front.map(|f| self.is_target(f));
        self.credit(up);
        self.on = new;
    }

    fn credit(&mut self, up: i64) {
        let to = up.min(self.end());
        let ms = (to - self.seen).max(0);
        self.seen = self.seen.max(to);
        match self.on {
            Some(true) => {
                self.within += ms;
                self.back += ms;
                if self.back >= BACK {
                    (self.away, self.next) = (0, self.each());
                }
            }
            Some(false) => {
                self.away += ms;
                self.back = 0;
            }
            None => {}
        }
    }

    pub fn going(&mut self, up: i64) -> Going {
        self.credit(up);
        let left = (self.end() - up).max(0);
        Going { name: self.list.name.clone(), left, within: self.within, is_away: self.on == Some(false) }
    }

    /// What to tell now, and after how many milliseconds to look again. After `Over` it is finished.
    pub fn look(&mut self, up: i64, held: impl FnOnce() -> bool) -> (Option<FocusNotice>, i64) {
        self.credit(up);
        let left = self.end() - up;
        if left <= 0 {
            return if held() { (None, HELD) } else { (Some(FocusNotice::Over { within: self.within, whole: self.whole() }), HELD) };
        }
        if self.on != Some(false) {
            return (None, left);
        }
        let wait = self.next - self.away;
        if wait > 0 {
            return (None, wait.min(left));
        }
        if held() {
            return (None, HELD.min(left));
        }
        self.next = self.away + self.each();
        (Some(FocusNotice::Away { ms: self.away }), self.each().min(left))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(site: bool, name: &str) -> Target {
        Target { site, name: name.into(), title: name.into() }
    }

    fn app(exe: &str, site: Option<&str>) -> Front {
        Front { exe: exe.into(), counted: true, site: site.map(Into::into) }
    }

    fn focus(mins: u16, away_secs: u32) -> Focus {
        let targets = vec![target(false, "write.exe"), target(true, "docs.example")];
        Focus::start(FocusList { name: "Study".into(), mins, away_secs, targets }, 0)
    }

    const S: i64 = SECOND;

    #[test]
    fn an_unnamed_old_list_is_called_target() {
        let old = ["Focus", "Focus 2", "Focus time", "Focus group 3", "Study", ""];
        let lists = old.map(|name| FocusList { name: name.into(), ..Default::default() }).to_vec();
        let mut s = FocusSettings { lists, chosen: 0 };
        s.repair();
        let names: Vec<_> = s.lists.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["Target", "Target 2", "Focus time", "Focus group 3", "Study", "Target 6"]);
    }

    #[test]
    fn the_word_focus_is_gone() {
        let notices = [FocusNotice::Away { ms: 90_000 }, FocusNotice::Over { within: 60_000, whole: 120_000 }];
        let mut texts: Vec<String> = notices.iter().flat_map(|n| n.texts().into_iter().chain([n.brief().in_one()])).collect();
        texts.extend(crate::alerts::Alert::ALL.iter().map(|a| a.name().to_string()));
        let mut lists = FocusSettings::default();
        lists.add();
        texts.extend(lists.lists.into_iter().map(|l| l.name));
        assert!(texts.iter().all(|t| !t.contains("ocus")), "{texts:?}");
    }

    #[test]
    fn an_app_and_everything_below_a_website_belong_to_it() {
        let f = focus(60, 300);
        assert!(f.is_target(&app("write.exe", None)) && f.is_target(&app("chrome.exe", Some("docs.example/a"))));
        assert!(!f.is_target(&app("chrome.exe", None)) && !f.is_target(&app("chrome.exe", Some("video.example"))));
    }

    #[test]
    fn a_reminder_comes_after_the_time_away_and_again_after_the_same_time() {
        let mut f = focus(60, 60);
        f.front(Some(&app("write.exe", None)), 0);
        assert_eq!(f.look(0, || panic!("nothing to ask")), (None, 60 * MINUTE));
        f.front(Some(&app("game.exe", None)), 100 * S);
        assert_eq!(f.look(100 * S, || false), (None, 60 * S));
        assert_eq!(f.look(160 * S, || false), (Some(FocusNotice::Away { ms: 60 * S }), 60 * S));
        assert_eq!(f.look(161 * S, || false), (None, 59 * S));
        assert_eq!(f.look(220 * S, || false).0, Some(FocusNotice::Away { ms: 120 * S }));
        assert_eq!(f.going(220 * S), Going { name: "Study".into(), left: 3380 * S, within: 100 * S, is_away: true });
    }

    #[test]
    fn a_short_look_back_does_not_begin_anew_but_a_longer_one_does() {
        let mut f = focus(60, 60);
        let (game, write) = (app("game.exe", None), app("write.exe", None));
        f.front(Some(&game), 0);
        f.front(Some(&write), 50 * S);
        f.front(Some(&game), 79 * S);
        assert_eq!(f.look(89 * S, || false).0, Some(FocusNotice::Away { ms: 60 * S }));
        f.front(Some(&write), 90 * S);
        f.front(Some(&game), 120 * S);
        assert_eq!(f.look(120 * S, || false), (None, 60 * S));
    }

    #[test]
    fn nobody_at_the_computer_is_not_away() {
        let mut f = focus(60, 60);
        f.front(Some(&app("game.exe", None)), 0);
        f.front(None, 30 * S);
        assert_eq!(f.look(20 * MINUTE, || false).0, None);
        f.front(Some(&app("game.exe", None)), 20 * MINUTE);
        assert_eq!(f.look(20 * MINUTE, || false), (None, 30 * S));
    }

    #[test]
    fn it_is_held_back_and_told_as_soon_as_possible() {
        let mut f = focus(2, 60);
        f.front(Some(&app("game.exe", None)), 0);
        assert_eq!(f.look(60 * S, || true), (None, MINUTE));
        assert_eq!(f.look(70 * S, || false).0, Some(FocusNotice::Away { ms: 70 * S }));
        assert_eq!(f.look(3 * MINUTE, || true), (None, HELD));
        assert_eq!(f.look(4 * MINUTE, || false).0, Some(FocusNotice::Over { within: 0, whole: 2 * MINUTE }));
    }

    #[test]
    fn the_result_counts_only_until_the_end() {
        let mut f = focus(10, 60);
        f.front(Some(&app("write.exe", None)), 2 * MINUTE);
        // The computer slept over the end.
        let (n, _) = f.look(50 * MINUTE, || false);
        assert_eq!(n, Some(FocusNotice::Over { within: 8 * MINUTE, whole: 10 * MINUTE }));
        assert_eq!(n.unwrap().texts()[1], "You stayed with it for 8 min of 10 min.");
        assert_eq!(FocusNotice::Away { ms: 90 * S }.texts()[1], "You have been away from it for 1 min 30 s.");
    }

    #[test]
    fn broken_lists_are_repaired() {
        let mut s: FocusSettings = serde_json::from_str(
            r#"{"chosen":9,"lists":[{"name":"  ","mins":0,"away_secs":0,"targets":[{"site":false,"name":" A.exe","title":"A"},
            {"site":false,"name":"a.EXE","title":"B"},{"site":true,"name":"","title":""}]}]}"#,
        )
        .unwrap();
        s.repair();
        assert_eq!((s.chosen, s.list().name.as_str(), s.list().mins, s.list().away_secs), (0, "Target 1", 1, 10));
        assert_eq!(s.list().targets, [Target { title: "A".into(), ..target(false, "a.exe") }]);
        s.lists.clear();
        s.repair();
        assert_eq!(s, FocusSettings::default());
        while s.add() {}
        assert_eq!((s.lists.len(), s.list().name.as_str()), (FocusSettings::MOST_LISTS, "Target 12"));
        (0..20).for_each(|_| s.remove());
        assert_eq!(s, FocusSettings::default(), "the last one is only emptied");
    }
}
