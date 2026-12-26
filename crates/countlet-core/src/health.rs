//! The parts of CountLet, what can go wrong in them, and what the user is told about it.

use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Component {
    Widget,
    Timer,
    Tray,
    Sound,
    Shortcuts,
    Snapping,
    Settings,
    Usage,
    Browsers,
    Ai,
    Startup,
    Calls,
}

impl Component {
    pub const ALL: [Component; 12] = [
        Component::Widget,
        Component::Timer,
        Component::Tray,
        Component::Sound,
        Component::Shortcuts,
        Component::Snapping,
        Component::Settings,
        Component::Usage,
        Component::Browsers,
        Component::Ai,
        Component::Startup,
        Component::Calls,
    ];

    /// Stays the same for ever, because it is in logs.
    pub fn code(self) -> &'static str {
        match self {
            Component::Widget => "TICKLET",
            Component::Timer => "TIMER",
            Component::Tray => "TRAY",
            Component::Sound => "SOUND",
            Component::Shortcuts => "SHORTCUTS",
            Component::Snapping => "SNAPPING",
            Component::Settings => "SETTINGS",
            Component::Usage => "USAGE",
            Component::Browsers => "BROWSERS",
            Component::Ai => "AI",
            Component::Startup => "STARTUP",
            Component::Calls => "CALLS",
        }
    }

    pub fn from_code(code: &str) -> Option<Component> {
        Component::ALL.into_iter().find(|c| c.code() == code)
    }

    pub fn name(self) -> &'static str {
        match self {
            Component::Widget => "TickLet",
            Component::Timer => "Timer and stopwatch",
            Component::Tray => "Tray icon",
            Component::Sound => "Alert sound",
            Component::Shortcuts => "Shortcuts",
            Component::Snapping => "Snapping",
            Component::Settings => "Settings file",
            Component::Usage => "Usage tracking",
            Component::Browsers => "Browser link",
            Component::Ai => "AI access",
            Component::Startup => "Launch at startup",
            Component::Calls => "Noticing calls",
        }
    }
}

/// Where the user can do something about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Remedy {
    /// It is a fault of CountLet or of the computer.
    Report,
    /// The page for shortcuts.
    Shortcuts,
    /// The page for usage tracking.
    Usage,
}

/// Every failure that CountLet can notice by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Problem {
    Start,
    TimerLate,
    TrayIcon,
    SoundPlay,
    ShortcutTaken,
    ShortcutsStart,
    SnapStart,
    SettingsSave,
    SettingsDamaged,
    RulesFaulty,
    UsageStart,
    UsageSave,
    UsageNewer,
    UsageDamaged,
    UsageDelete,
    LinkRegister,
    LinkExtension,
    LinkRelay,
    AiRead,
    StartupSet,
    CallsWatch,
}

struct Facts {
    code: &'static str,
    of: Component,
    /// For the report, in plain words.
    what: &'static str,
    title: &'static str,
    detail: &'static str,
    remedy: Remedy,
    /// So many failures in a row until the user is told. What is tried again before it is reported here needs only 1. 0 means never: only the page shows it.
    tell_after: u32,
}

const TIMER_FINE: &str = "The timer still works normally.";

impl Problem {
    pub const ALL: [Problem; 21] = [
        Problem::Start,
        Problem::TimerLate,
        Problem::TrayIcon,
        Problem::SoundPlay,
        Problem::ShortcutTaken,
        Problem::ShortcutsStart,
        Problem::SnapStart,
        Problem::SettingsSave,
        Problem::SettingsDamaged,
        Problem::RulesFaulty,
        Problem::UsageStart,
        Problem::UsageSave,
        Problem::UsageNewer,
        Problem::UsageDamaged,
        Problem::UsageDelete,
        Problem::LinkRegister,
        Problem::LinkExtension,
        Problem::LinkRelay,
        Problem::AiRead,
        Problem::StartupSet,
        Problem::CallsWatch,
    ];

    fn facts(self) -> Facts {
        use Component as C;
        use Remedy::*;
        let facts = |code, of, what, title, detail, remedy, tell_after| Facts { code, of, what, title, detail, remedy, tell_after };
        match self {
            Problem::Start => facts("WIDGET-START", C::Widget, "CountLet could not start",
                "CountLet couldn't start", "Try opening it again.", Report, 0),
            Problem::TimerLate => facts("TIMER-LATE", C::Timer, "the display was updated much too late",
                "The timer display fell behind", "The time itself is still correct.", Report, 0),
            Problem::TrayIcon => facts("TRAY-ICON", C::Tray, "clicks on the tray icon could not be received",
                "The tray icon isn't responding", "You can still open Settings from TickLet.", Report, 1),
            Problem::SoundPlay => facts("SOUND-PLAY", C::Sound, "the alert sound could not be played",
                "The alert sound couldn't play", "CountLet still shows when time is up. Try another sound.", Report, 1),
            Problem::ShortcutTaken => facts("SHORTCUT-TAKEN", C::Shortcuts, "another app uses the same shortcut",
                "A shortcut isn't available", "Another app already uses it. Choose a different one.", Shortcuts, 0),
            Problem::ShortcutsStart => facts("SHORTCUT-START", C::Shortcuts, "shortcuts could not be set up",
                "Shortcuts aren't working", TIMER_FINE, Report, 1),
            Problem::SnapStart => facts("SNAP-START", C::Snapping, "windows could not be watched",
                "Snapping has stopped", "CountLet can't detect other windows. The timer still works normally.", Report, 1),
            Problem::SettingsSave => facts("SETTINGS-SAVE", C::Settings, "the settings could not be written",
                "Your settings couldn't be saved", "Your latest changes may be lost when CountLet closes.", Report, 1),
            Problem::SettingsDamaged => facts("SETTINGS-DAMAGED", C::Settings, "the settings file was damaged",
                "Your settings were reset", "The settings file was damaged. CountLet kept a copy and restored the defaults.", Report, 1),
            Problem::RulesFaulty => facts("RULES-FAULTY", C::Usage, "an exclusion rule cannot be used",
                "An exclusion rule isn't working", "Something you excluded may be recorded. Please correct the rule.", Usage, 1),
            Problem::UsageStart => facts("USAGE-START", C::Usage, "tracking could not start",
                "Usage tracking couldn't start", TIMER_FINE, Report, 1),
            Problem::UsageSave => facts("USAGE-SAVE", C::Usage, "the data could not be written",
                "Usage tracking has stopped", "Your usage data couldn't be saved. The timer still works normally.", Report, 3),
            Problem::UsageNewer => facts("USAGE-NEWER", C::Usage, "the data was made by a newer version",
                "Usage tracking is paused", "Your usage data was created by a newer version of CountLet. Please update.", Report, 1),
            Problem::UsageDamaged => facts("USAGE-DAMAGED", C::Usage, "the database was damaged",
                "Your usage data was damaged", "CountLet kept a copy and started a new record.", Report, 1),
            Problem::UsageDelete => facts("USAGE-DELETE", C::Usage, "the data could not be deleted",
                "Your usage data couldn't be deleted", "It is still on this computer. Please try again.", Report, 1),
            Problem::LinkRegister => facts("LINK-REGISTER", C::Browsers, "browsers could not be told where CountLet is",
                "Browsers can't connect to CountLet", "Websites aren't recorded for now. App tracking still works.", Report, 1),
            Problem::LinkExtension => facts("LINK-EXTENSION", C::Browsers, "the extension could not be written",
                "The browser extension couldn't be prepared", "Websites aren't recorded for now. App tracking still works.", Report, 1),
            Problem::LinkRelay => facts("LINK-RELAY", C::Browsers, "the link to a browser broke",
                "A browser lost its connection", "Websites aren't recorded until the browser reconnects.", Report, 0),
            Problem::AiRead => facts("AI-READ", C::Ai, "the usage data could not be read for an AI app",
                "An AI app couldn't read your usage", TIMER_FINE, Report, 0),
            Problem::StartupSet => facts("STARTUP-SET", C::Startup, "Windows refused the change",
                "Launch at startup couldn't be changed", "Windows didn't allow the change.", Report, 1),
            Problem::CallsWatch => facts("CALLS-WATCH", C::Calls, "Windows did not tell which apps use sound",
                "Calls can't be noticed", "Turn on In a call in the quick panel before a call.", Report, 0),
        }
    }

    /// Stays the same for ever, because it is in logs and reports.
    pub fn code(self) -> &'static str {
        self.facts().code
    }

    pub fn from_code(code: &str) -> Option<Problem> {
        Problem::ALL.into_iter().find(|p| p.code() == code)
    }

    pub fn of(self) -> Component {
        self.facts().of
    }

    pub fn what(self) -> &'static str {
        self.facts().what
    }

    pub fn title(self) -> &'static str {
        self.facts().title
    }

    pub fn detail(self) -> &'static str {
        self.facts().detail
    }

    pub fn remedy(self) -> Remedy {
        self.facts().remedy
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub times: u32,
    pub since: String,
    /// The error number of Windows or of the database.
    pub number: i64,
    pub ongoing: bool,
    in_a_row: u32,
    told: bool,
}

/// What has failed since CountLet was opened.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Health {
    seen: BTreeMap<Problem, Seen>,
}

impl Health {
    /// True when the user should be told now.
    pub fn failed(&mut self, p: Problem, number: i64, time: &str) -> bool {
        let new = Seen { times: 0, since: time.into(), number, ongoing: true, in_a_row: 0, told: false };
        let s = self.seen.entry(p).or_insert(new);
        (s.times, s.in_a_row) = (s.times.saturating_add(1), s.in_a_row.saturating_add(1));
        (s.number, s.ongoing) = (number, true);
        let after = p.facts().tell_after;
        let tell = !s.told && after > 0 && s.in_a_row >= after;
        s.told |= tell;
        tell
    }

    /// True if it had failed before.
    pub fn works(&mut self, p: Problem) -> bool {
        self.seen.get_mut(&p).is_some_and(|s| {
            s.in_a_row = 0;
            std::mem::take(&mut s.ongoing)
        })
    }

    pub fn seen(&self, p: Problem) -> Option<&Seen> {
        self.seen.get(&p)
    }

    pub fn problem(&self, c: Component) -> Option<Problem> {
        self.seen.iter().find(|(p, s)| p.of() == c && s.ongoing).map(|(p, _)| *p)
    }

    /// The most recent kind of failure that still goes on, for a report without a certain subject.
    pub fn any(&self) -> Option<Problem> {
        let ongoing = self.seen.iter().filter(|(_, s)| s.ongoing);
        ongoing.max_by(|(_, a), (_, b)| a.since.cmp(&b.since)).map(|(p, _)| *p)
    }

    /// How many components have a problem now.
    pub fn failing(&self) -> usize {
        Component::ALL.into_iter().filter(|c| self.problem(*c).is_some()).count()
    }

    /// Whether all is well, and a sentence about it.
    pub fn summary(&self) -> (bool, String) {
        let all = Component::ALL.len();
        let bad: Vec<_> = Component::ALL.into_iter().filter(|c| self.problem(*c).is_some()).collect();
        match bad[..] {
            [] => (true, format!("All {all} components are working")),
            [one] => (false, format!("{} of {all} components working. {} needs attention", all - 1, one.name())),
            _ => (false, format!("{} of {all} components working. {} need attention", all - bad.len(), bad.len())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_problem_has_its_own_code_and_words() {
        let mut codes: Vec<_> = Problem::ALL.iter().map(|p| p.code()).collect();
        codes.sort();
        codes.dedup();
        assert_eq!(codes.len(), Problem::ALL.len());
        for p in Problem::ALL {
            assert_eq!(Problem::from_code(p.code()), Some(p));
            assert!(p.title().chars().count() <= 44 && !p.title().ends_with('.'), "{} is too long for the card", p.title());
            assert!(p.detail().chars().count() <= 92 && p.detail().ends_with('.'), "{}", p.detail());
        }
        assert_eq!(Problem::from_code("X"), None);
    }

    #[test]
    fn the_user_is_told_once() {
        let mut h = Health::default();
        assert!(h.failed(Problem::SoundPlay, 1, "a"));
        assert!(!h.failed(Problem::SoundPlay, 2, "b"));
        assert!(h.works(Problem::SoundPlay) && !h.works(Problem::SoundPlay));
        assert!(!h.failed(Problem::SoundPlay, 3, "c"), "not again in this run");
        let s = h.seen(Problem::SoundPlay).unwrap();
        assert_eq!((s.times, s.since.as_str(), s.number), (3, "a", 3));
    }

    #[test]
    fn a_failure_that_may_pass_is_told_only_if_it_stays() {
        let mut h = Health::default();
        assert_eq!([1, 2].map(|_| h.failed(Problem::UsageSave, 10, "a")), [false; 2]);
        h.works(Problem::UsageSave);
        assert_eq!([1, 2, 3, 4].map(|_| h.failed(Problem::UsageSave, 10, "a")), [false, false, true, false]);
        assert!(!h.failed(Problem::ShortcutTaken, 0, "a"), "only on its page");
    }

    #[test]
    fn a_summary_for_the_page() {
        let mut h = Health::default();
        assert_eq!(h.summary(), (true, "All 12 components are working".into()));
        assert_eq!(h.any(), None);
        h.failed(Problem::LinkRegister, 5, "a");
        assert_eq!(h.summary(), (false, "11 of 12 components working. Browser link needs attention".into()));
        h.failed(Problem::LinkExtension, 5, "b");
        h.failed(Problem::SoundPlay, 5, "c");
        assert_eq!(h.summary().1, "10 of 12 components working. 2 need attention");
        assert_eq!((h.problem(Component::Sound), h.any()), (Some(Problem::SoundPlay), Some(Problem::SoundPlay)));
        h.works(Problem::SoundPlay);
        assert_eq!((h.problem(Component::Sound), h.any()), (None, Some(Problem::LinkExtension)));
    }
}
