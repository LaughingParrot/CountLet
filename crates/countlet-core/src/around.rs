//! The panel around TickLet: what its buttons say about the app or website in front, and what they change.

use crate::{
    browser::{called, exactness, is_inside, is_within, placed, PRIVATE_KEY},
    rules::Rules,
    settings::{Limit, Pause, Settings, Shape, Tracks},
};

/// So long Do not disturb lasts from here.
const QUIET: i64 = 3_600_000;
/// The limits that a click goes through, in minutes.
const LIMITS: [u16; 8] = [30, 60, 120, 180, 240, 300, 360, u16::MAX];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Deed {
    SwitchShape,
    Target,
    DoNotDisturb,
    TickLet,
    Tracking,
    Alerts,
    TimeLimit,
    Snapping,
    CallApp,
}

/// What TickLet belongs to at the moment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Here {
    /// The file of the app in lower case, or empty for the empty desktop.
    pub exe: String,
    /// What the user reads.
    pub title: String,
    /// The website in it, if CountLet may know it, or the page of the browser or private window, see `Shown::key`.
    pub site: Option<String>,
    /// TickLet sits in a title bar or floats over one.
    pub in_title_bar: bool,
    pub target_runs: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Button {
    pub deed: Deed,
    pub on: bool,
    pub usable: bool,
    /// What it is and how it stands, for the mouse on it and for screen readers.
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Around {
    /// The app or website that the second row is about.
    pub title: String,
    pub all: Vec<Button>,
    pub here: Vec<Button>,
    pub asks_fit: bool,
}

impl Here {
    fn thing(&self) -> (bool, &str) {
        self.site.as_deref().map_or((false, &self.exe), |s| (true, s))
    }

    /// What a call belongs to. Only a website can be called with, so it is the browser for everything else in it.
    fn caller(&self) -> (bool, &str) {
        match self.site.as_deref() {
            Some(s) if !is_inside(s) => (true, s),
            _ => (false, &self.exe),
        }
    }

    /// The daily limit for exactly this.
    fn limit<'a>(&self, s: &'a Settings) -> Option<&'a Limit> {
        let (site, name) = self.thing();
        limit_for(s, site, &if site { placed(name, &self.exe) } else { name.to_owned() })
    }
}

/// The daily limit for an app or website. Of several that hold for a website it is the one that is meant most exactly.
pub fn limit_for<'a>(s: &'a Settings, site: bool, name: &str) -> Option<&'a Limit> {
    let holds = |l: &&Limit| l.site == site && if site { is_within(name, &l.name) } else { l.name == name };
    s.health.limits.iter().filter(holds).max_by_key(|l| exactness(&l.name))
}

/// The next daily limit: from none through the usual ones to none again.
pub fn next_limit(now: Option<u16>) -> Option<u16> {
    let now = now.unwrap_or(0);
    LIMITS.into_iter().find(|l| *l > now).filter(|l| *l < u16::MAX)
}

fn button(deed: Deed, what: &str, on: bool) -> Button {
    Button { deed, on, usable: true, name: format!("{what}: {}", if on { "on" } else { "off" }) }
}

/// Grey, because something else has to be on first.
fn needs(deed: Deed, what: &str, other: &str) -> Button {
    Button { deed, on: false, usable: false, name: format!("{what}: needs {other}") }
}

fn short(mins: u16) -> String {
    match (mins / 60, mins % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

pub fn around(s: &Settings, h: &Here, now: i64) -> Around {
    let tracks = s.tracks(now) == Tracks::On;
    let shape = Button {
        deed: Deed::SwitchShape,
        on: s.shape == Shape::Disc,
        usable: true,
        name: format!("Shape: {}", if s.shape == Shape::Disc { "disc" } else { "pill" }),
    };
    let target = if tracks { button(Deed::Target, "Target", h.target_runs) } else { needs(Deed::Target, "Target", "tracking") };
    let all = vec![
        shape,
        target,
        button(Deed::DoNotDisturb, "Do not disturb", s.health.is_paused(now)),
        button(Deed::TickLet, "TickLet", s.ticklet),
    ];
    let title = h.site.as_deref().map_or_else(|| h.title.clone(), called);
    let here = if h.exe.is_empty() { Vec::new() } else { about(s, h, tracks) };
    let asks_fit = h.in_title_bar && !here.is_empty();
    Around { title: if here.is_empty() { String::new() } else { title }, all, here, asks_fit }
}

fn about(s: &Settings, h: &Here, tracks: bool) -> Vec<Button> {
    let (site, name) = h.thing();
    let recorded = !is_untracked(s, site, name);
    let tracking = if tracks { button(Deed::Tracking, "Tracking", recorded) } else { needs(Deed::Tracking, "Tracking", "usage tracking") };
    let limit = match site {
        true if is_inside(name) => "Time limit",
        true => "Site limit",
        false => "App limit",
    };
    let (by_site, caller) = h.caller();
    let own = |deed, what, b: Button| match () {
        _ if !tracks || !recorded => needs(deed, what, "tracking"),
        _ if !s.health.on => needs(deed, what, "reminders"),
        _ => b,
    };
    let mins = h.limit(s).map(|l| l.mins);
    let time_limit = Button {
        deed: Deed::TimeLimit,
        on: mins.is_some(),
        usable: true,
        name: format!("{limit}: {}", mins.map_or("off".into(), short)),
    };
    let snapping = match s.snap.title_bar {
        true => button(Deed::Snapping, "Snapping", !s.snap.is_excepted(&h.exe)),
        false => needs(Deed::Snapping, "Snapping", "title bars"),
    };
    vec![
        tracking,
        own(Deed::Alerts, "Alerts", button(Deed::Alerts, "Alerts", !s.health.is_silent(site, name))),
        own(Deed::TimeLimit, limit, time_limit),
        snapping,
        button(Deed::CallApp, if by_site { "Call site" } else { "Call app" }, s.health.calls.has(by_site, caller)),
    ]
}

pub(crate) fn is_untracked(s: &Settings, site: bool, name: &str) -> bool {
    if site && name == PRIVATE_KEY {
        !s.usage.private
    } else if site { s.usage.is_excepted_site(name) } else { s.usage.is_excepted(name) }
}

/// Changes what one of the buttons stands for, in the same lists as the settings. False if a rule that the user has
/// written for more than this app or website stands against it.
pub fn press(s: &mut Settings, deed: Deed, h: &Here, now: i64) -> bool {
    let (site, name) = h.thing();
    let turn = |rules: &mut Rules| {
        let listed = rules.matches(name);
        rules.set(name, !listed)
    };
    match deed {
        Deed::DoNotDisturb => {
            let on = !s.health.is_paused(now);
            s.health.pause(on.then_some(Pause::Until(now + QUIET)));
        }
        Deed::Tracking if site && name == PRIVATE_KEY => s.usage.private = !s.usage.private,
        Deed::Tracking => return turn(if site { &mut s.usage.hidden_sites } else { &mut s.usage.hidden_apps }),
        Deed::Alerts => return turn(if site { &mut s.health.own_off_sites } else { &mut s.health.regular_except }),
        Deed::TimeLimit => {
            let old = h.limit(s).cloned();
            let new = old.clone().unwrap_or(Limit {
                site,
                name: name.into(),
                title: if site { called(name) } else { h.title.clone() },
                ..Default::default()
            });
            match next_limit(old.map(|l| l.mins)) {
                Some(mins) => s.health.set_limit(Limit { mins, free_until: None, ..new }),
                None => s.health.limits.retain(|l| (l.site, &l.name) != (new.site, &new.name)),
            }
        }
        Deed::Snapping => {
            let on = s.snap.is_excepted(&h.exe);
            s.snap.except(&h.exe, !on);
        }
        Deed::CallApp => {
            let (site, name) = h.caller();
            let on = !s.health.calls.has(site, name);
            s.health.calls.set(site, name, on);
        }
        Deed::SwitchShape | Deed::Target | Deed::TickLet => {}
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_on() -> Settings {
        let mut s = Settings::default();
        (s.usage.on, s.usage.sites, s.health.on) = (true, true, true);
        s
    }

    fn app(exe: &str) -> Here {
        Here { exe: exe.into(), title: "An App".into(), ..Default::default() }
    }

    fn site(name: &str) -> Here {
        Here { site: Some(name.into()), ..app("browser.exe") }
    }

    fn get(s: &Settings, h: &Here, d: Deed) -> Button {
        let a = around(s, h, 0);
        a.all.into_iter().chain(a.here).find(|b| b.deed == d).unwrap()
    }

    const OWN: [Deed; 5] = [Deed::Tracking, Deed::Alerts, Deed::TimeLimit, Deed::Snapping, Deed::CallApp];

    #[test]
    fn no_row_for_the_empty_desktop() {
        let a = around(&all_on(), &Here::default(), 0);
        assert_eq!((a.all.len(), a.here.len(), a.asks_fit, a.title.as_str()), (4, 0, false, ""));
    }

    #[test]
    fn fits_is_asked_only_in_a_title_bar() {
        assert!(!around(&all_on(), &app("a.exe"), 0).asks_fit);
        assert!(around(&all_on(), &Here { in_title_bar: true, ..app("a.exe") }, 0).asks_fit);
    }

    #[test]
    fn green_means_on() {
        let mut s = all_on();
        let h = app("a.exe");
        assert_eq!(OWN.map(|d| get(&s, &h, d).on), [true, true, false, true, false]);
        for d in OWN {
            let before = (s.clone(), get(&s, &h, d));
            assert!(press(&mut s, d, &h, 0));
            assert_ne!(get(&s, &h, d).on, before.1.on, "{d:?}");
            s = before.0;
        }
        s.usage.hidden_apps.add("a.exe");
        assert_eq!(get(&s, &h, Deed::Tracking).name, "Tracking: off");
    }

    #[test]
    fn a_second_click_takes_it_back() {
        for h in [app("a.exe"), site("a.org")] {
            for d in [Deed::Tracking, Deed::Alerts, Deed::Snapping, Deed::CallApp, Deed::DoNotDisturb] {
                let mut s = all_on();
                press(&mut s, d, &h, 0);
                assert_ne!(s, all_on(), "{d:?}");
                press(&mut s, d, &h, 0);
                assert_eq!(s, all_on(), "{d:?}");
            }
        }
    }

    #[test]
    fn a_page_of_a_browser_and_private_windows_have_their_own_entries() {
        for (key, title) in [("page:wallet", "Wallet page"), (PRIVATE_KEY, "Private browsing")] {
            let mut s = all_on();
            s.usage.private = true;
            let h = site(key);
            assert_eq!(around(&s, &h, 0).title, title);
            for d in [Deed::Tracking, Deed::Alerts, Deed::TimeLimit] {
                let before = (s.clone(), get(&s, &h, d).on);
                assert!(press(&mut s, d, &h, 0));
                assert_ne!(get(&s, &h, d).on, before.1, "{key} {d:?}");
                assert_eq!(get(&s, &site("a.org"), d), get(&before.0, &site("a.org"), d), "nothing else");
                if d == Deed::TimeLimit {
                    assert_eq!((s.health.limits[0].name.as_str(), s.health.limits[0].title.as_str()), (key, title));
                }
                s = before.0;
            }
            assert!(press(&mut s, Deed::CallApp, &h, 0));
            assert!(s.health.calls.has(false, "browser.exe"), "no website to call with, so it is the browser");
        }
    }

    #[test]
    fn a_website_changes_only_its_own_lists() {
        let (h, browser) = (site("a.org"), app("browser.exe"));
        for d in [Deed::Tracking, Deed::Alerts, Deed::TimeLimit, Deed::CallApp] {
            let mut s = all_on();
            press(&mut s, d, &h, 0);
            assert_eq!(around(&s, &browser, 0).here, around(&all_on(), &browser, 0).here, "{d:?}");
            assert_ne!(get(&s, &h, d), get(&all_on(), &h, d), "{d:?}");
        }
        assert_eq!(around(&all_on(), &h, 0).title, "a.org");
    }

    #[test]
    fn snapping_always_belongs_to_the_app() {
        let mut s = all_on();
        press(&mut s, Deed::Snapping, &site("a.org"), 0);
        assert_eq!(get(&s, &app("browser.exe"), Deed::Snapping).name, "Snapping: off");
        assert_eq!(get(&s, &site("b.org"), Deed::Snapping).name, "Snapping: off");
    }

    #[test]
    fn without_tracking_alerts_and_limit_are_grey_and_kept() {
        let mut s = all_on();
        let h = app("a.exe");
        press(&mut s, Deed::TimeLimit, &h, 0);
        press(&mut s, Deed::Alerts, &h, 0);
        press(&mut s, Deed::Tracking, &h, 0);
        for d in [Deed::Alerts, Deed::TimeLimit] {
            let b = get(&s, &h, d);
            assert!(!b.usable && !b.on && b.name.ends_with("needs tracking"), "{b:?}");
        }
        assert!(get(&s, &h, Deed::CallApp).usable);
        press(&mut s, Deed::Tracking, &h, 0);
        assert_eq!((get(&s, &h, Deed::TimeLimit).name.as_str(), get(&s, &h, Deed::Alerts).name.as_str()), ("App limit: 30 min", "Alerts: off"));
        s.usage.on = false;
        assert!([Deed::Target, Deed::Tracking, Deed::Alerts, Deed::TimeLimit].iter().all(|d| !get(&s, &h, *d).usable));
        let mut s = all_on();
        s.health.on = false;
        assert_eq!(get(&s, &h, Deed::Alerts).name, "Alerts: needs reminders");
    }

    #[test]
    fn limits_go_round() {
        let (mut s, h) = (all_on(), site("a.org"));
        let mut seen = Vec::new();
        for _ in 0..9 {
            seen.push(get(&s, &h, Deed::TimeLimit).name);
            press(&mut s, Deed::TimeLimit, &h, 0);
        }
        let expected = ["off", "30 min", "1 h", "2 h", "3 h", "4 h", "5 h", "6 h", "off"].map(|t| format!("Site limit: {t}"));
        assert_eq!(seen, expected);
        assert_eq!((next_limit(Some(45)), next_limit(Some(700))), (Some(60), None));
    }

    #[test]
    fn a_limit_keeps_what_it_does() {
        let (mut s, h) = (all_on(), app("a.exe"));
        s.health.set_limit(Limit { name: "a.exe".into(), title: "Mine".into(), mins: 45, pause: true, ..Default::default() });
        press(&mut s, Deed::TimeLimit, &h, 0);
        let l = &s.health.limits[0];
        assert_eq!((l.mins, l.pause, l.title.as_str()), (60, true, "Mine"));
    }

    #[test]
    fn a_rule_for_more_stays() {
        let mut s = all_on();
        s.usage.hidden_apps = Rules::new(crate::rules::Kind::Apps, "# mine\na*\n");
        let before = s.clone();
        assert!(!press(&mut s, Deed::Tracking, &app("a.exe"), 0));
        assert_eq!(s, before);
    }

    #[test]
    fn do_not_disturb_lasts_an_hour() {
        let mut s = all_on();
        press(&mut s, Deed::DoNotDisturb, &Here::default(), 1000);
        assert_eq!(s.health.paused_until, Some(Pause::Until(3_601_000)));
    }
}
