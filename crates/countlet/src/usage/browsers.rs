//! What the browsers with the extension show.

use countlet_core::{
    browser::{Page, Shown},
    usage::Stamp,
};
use std::collections::BTreeMap;

/// A browser tells a little later than Windows that its window is in front.
pub const SETTLE_MS: u32 = 1000;

struct Relay {
    window: isize,
    exe: String,
    page: Page,
    /// What the browser calls the window with this page.
    number: Option<u32>,
    /// Whether the extension may see private windows, once it has said so.
    private: Option<bool>,
    /// What it has shown last while it was in front.
    said: Option<Shown>,
}

/// A browser with the extension.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Connected {
    pub exe: String,
    /// The connections of its profiles.
    pub relays: Vec<isize>,
    /// Whether all its profiles let the extension see private windows. Nothing if one has not said it yet.
    pub private: Option<bool>,
}

/// A window of a browser, and what it showed when it was last in front.
struct Tab {
    window: isize,
    relay: isize,
    number: Option<u32>,
    /// See `Shown::key`.
    site: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Now {
    /// What to save, or nothing, since then.
    Known(Option<Shown>, Stamp),
    /// None of the windows that the extension can see is in front. Perhaps it does not know yet.
    Unsure,
}

#[derive(Default)]
pub struct Browsers {
    relays: Vec<Relay>,
    tabs: Vec<Tab>,
    unsure: Option<Stamp>,
}

impl Browsers {
    /// True if the list of connected browsers has changed.
    pub fn heard(&mut self, window: isize, exe: &str, page: Option<(Page, Option<u32>)>) -> bool {
        if let Some(r) = self.relays.iter_mut().find(|r| r.window == window) {
            if let Some((page, number)) = page {
                // A window of the browser itself may take its place for a moment, such as that of the extension.
                if page != Page::Elsewhere {
                    r.said = page.shown().cloned();
                }
                (r.page, r.number) = (page, number);
            }
            return false;
        }
        let (page, number) = page.unwrap_or((Page::Elsewhere, None));
        let said = page.shown().cloned();
        self.relays.push(Relay { window, exe: exe.into(), page, number, private: None, said });
        true
    }

    /// Forgets those that have ended. True if there were any.
    pub fn check(&mut self, exists: impl Fn(isize) -> bool) -> bool {
        let before = self.relays.len();
        self.relays.retain(|r| exists(r.window));
        self.tabs.retain(|t| exists(t.relay));
        self.relays.len() < before
    }

    pub fn gone(&mut self, window: isize) -> bool {
        self.check(|w| w != window)
    }

    /// The extension has said whether it may see private windows. True if that is news.
    pub fn allows(&mut self, window: isize, private: bool) -> bool {
        let relay = self.relays.iter_mut().find(|r| r.window == window);
        relay.is_some_and(|r| r.private.replace(private) != Some(private))
    }

    /// What this connection has shown last while its browser was in front.
    pub fn said(&self, window: isize) -> Option<&Shown> {
        self.relays.iter().find(|r| r.window == window).and_then(|r| r.said.as_ref())
    }

    /// The connected browsers, each once.
    pub fn connected(&self) -> Vec<Connected> {
        let mut all: BTreeMap<&str, (Option<bool>, Vec<isize>)> = BTreeMap::new();
        for r in &self.relays {
            let (private, relays) = all.entry(&r.exe).or_insert((Some(true), Vec::new()));
            relays.push(r.window);
            *private = match (*private, r.private) {
                (Some(false), _) | (_, Some(false)) => Some(false),
                (Some(true), Some(true)) => Some(true),
                _ => None,
            };
        }
        all.into_iter().map(|(exe, (private, relays))| Connected { exe: exe.into(), relays, private }).collect()
    }

    /// What `exe`, which is in front, shows. `marked`: Windows itself shows that the window is private. `settled`: a
    /// moment has passed since it was last unsure, and a window of this program really is in front.
    pub fn now(&mut self, exe: Option<&str>, marked: bool, settled: bool, at: Stamp) -> Now {
        if exe.is_some() && marked {
            self.unsure = None;
            return Now::Known(Some(Shown::Private), at);
        }
        let mut mine = self.relays.iter().filter(|r| exe.is_some_and(|e| e.eq_ignore_ascii_case(&r.exe))).peekable();
        if mine.peek().is_none() {
            // An app without the extension.
            self.unsure = None;
            return Now::Known(None, at);
        }
        let front = mine.find(|r| r.page != Page::Elsewhere).map(|r| r.page.clone());
        match front {
            Some(page) => {
                self.unsure = None;
                Now::Known(if let Page::Shown(s) = page { Some(s) } else { None }, at)
            }
            None if settled && self.unsure.is_some() => {
                Now::Known(None, self.unsure.unwrap_or(at))
            }
            None => {
                self.unsure.get_or_insert(at);
                Now::Unsure
            }
        }
    }

    /// A window of `exe` has come to the front. What its extensions said before may be about another
    /// window, so it no longer counts. Gives those to ask.
    pub fn came_to_front(&mut self, exe: &str) -> Vec<isize> {
        let mine = self.relays.iter_mut().filter(|r| r.exe.eq_ignore_ascii_case(exe));
        mine.map(|r| {
            r.page = Page::Elsewhere;
            r.window
        })
        .collect()
    }

    /// `window` of `exe` is in front, and what the extension has said is about it.
    pub fn is_shown_in(&mut self, window: isize, exe: &str) {
        let telling = self.relays.iter_mut().find(|r| r.exe.eq_ignore_ascii_case(exe) && r.page != Page::Elsewhere);
        let Some(r) = telling else { return };
        // The browser gives each number to one window only.
        self.tabs.retain(|t| t.window != window && !(t.relay == r.window && t.number.is_some() && t.number == r.number));
        if let Page::Shown(shown) = &r.page {
            self.tabs.push(Tab { window, relay: r.window, number: r.number, site: shown.key() });
        }
    }

    /// Windows itself shows that this window is private. It stays so until it closes.
    pub fn is_private(&mut self, window: isize) {
        self.tabs.retain(|t| t.window != window);
        self.tabs.push(Tab { window, relay: window, number: None, site: Shown::Private.key() });
    }

    /// Another tab is open now in a window that may be in the background.
    pub fn left(&mut self, relay: isize, number: u32) {
        self.tabs.retain(|t| (t.relay, t.number) != (relay, Some(number)));
    }

    /// Every window with what it shows.
    pub fn shown(&self) -> Vec<(isize, String)> {
        self.tabs.iter().map(|t| (t.window, t.site.clone())).collect()
    }

    /// What a window shows, also in the background.
    pub fn site_in(&self, window: isize) -> Option<&str> {
        self.tabs.iter().find(|t| t.window == window).map(|t| t.site.as_str())
    }

    pub fn keep_windows(&mut self, exists: impl Fn(isize) -> bool) {
        self.tabs.retain(|t| exists(t.window));
    }

    /// The connections, each the way to one browser profile.
    pub fn relays(&self) -> Vec<isize> {
        self.relays.iter().map(|r| r.window).collect()
    }

    /// The browser at the other end of this connection.
    pub fn exe_of(&self, relay: isize) -> &str {
        self.relays.iter().find(|r| r.window == relay).map_or("", |r| &r.exe)
    }

    /// Another period begins, so an earlier doubt no longer matters.
    pub fn starts_anew(&mut self) {
        self.unsure = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(ms: i64) -> Stamp {
        Stamp { wall: ms, up: ms }
    }

    fn site(name: &str) -> (Page, Option<u32>) {
        (Page::Shown(Shown::Site(name.into())), None)
    }

    fn names(b: &Browsers) -> Vec<String> {
        b.connected().into_iter().map(|c| c.exe).collect()
    }

    fn elsewhere() -> (Page, Option<u32>) {
        (Page::Elsewhere, None)
    }

    #[test]
    fn the_sites_of_windows_in_the_background() {
        let mut b = Browsers::default();
        let in_window = |name: &str, n: u32| Some((site(name).0, Some(n)));
        b.is_shown_in(100, "chrome.exe");
        b.heard(1, "chrome.exe", in_window("a.org", 7));
        b.is_shown_in(100, "chrome.exe");
        b.heard(1, "chrome.exe", in_window("b.org", 8));
        b.is_shown_in(200, "chrome.exe");
        assert_eq!((b.site_in(100), b.site_in(200), b.site_in(300)), (Some("a.org"), Some("b.org"), None));
        // The other tab in the window in front replaces the first one.
        b.heard(1, "chrome.exe", in_window("c.org", 8));
        b.is_shown_in(200, "chrome.exe");
        assert_eq!((b.site_in(100), b.site_in(200)), (Some("a.org"), Some("c.org")));
        b.left(2, 7);
        assert_eq!(b.site_in(100), Some("a.org"), "another browser has the same number");
        b.left(1, 7);
        assert_eq!((b.site_in(100), b.site_in(200)), (None, Some("c.org")));
        b.heard(1, "chrome.exe", Some((Page::Nothing, None)));
        b.is_shown_in(200, "chrome.exe");
        assert_eq!(b.site_in(200), None);
        // An extension of before numbers no windows.
        b.heard(1, "chrome.exe", Some(site("a.org")));
        b.is_shown_in(100, "chrome.exe");
        b.is_shown_in(200, "chrome.exe");
        assert_eq!((b.site_in(100), b.site_in(200)), (Some("a.org"), Some("a.org")));
        b.keep_windows(|w| w == 200);
        assert_eq!((b.site_in(100), b.site_in(200)), (None, Some("a.org")));
        b.gone(1);
        assert_eq!((b.site_in(200), b.relays().len()), (None, 0));
    }

    fn known(name: &str, ms: i64) -> Now {
        Now::Known(Some(Shown::Site(name.into())), at(ms))
    }

    #[test]
    fn the_site_of_the_browser_in_front() {
        let mut b = Browsers::default();
        assert_eq!(b.now(Some("chrome.exe"), false, false, at(1)), Now::Known(None, at(1)), "no extension");
        assert!(b.heard(1, "chrome.exe", Some(site("a.org"))));
        assert!(!b.heard(1, "chrome.exe", Some(site("b.org"))));
        assert_eq!(b.now(Some("Chrome.exe"), false, false, at(2)), known("b.org", 2));
        assert_eq!(b.now(Some("code.exe"), false, false, at(3)), Now::Known(None, at(3)));
        assert_eq!(b.now(None, false, false, at(3)), Now::Known(None, at(3)));
        b.heard(1, "chrome.exe", None);
        assert_eq!(b.now(Some("chrome.exe"), false, false, at(4)), known("b.org", 4), "a question changes nothing");
        b.heard(1, "chrome.exe", Some((Page::Nothing, None)));
        assert_eq!(b.now(Some("chrome.exe"), false, false, at(5)), Now::Known(None, at(5)));
    }

    #[test]
    fn a_window_that_no_extension_sees_is_only_time_in_the_browser() {
        let mut b = Browsers::default();
        b.heard(1, "chrome.exe", Some(elsewhere()));
        assert_eq!(b.now(Some("chrome.exe"), false, false, at(100)), Now::Unsure);
        assert_eq!(b.now(Some("chrome.exe"), false, false, at(600)), Now::Unsure);
        assert_eq!(b.now(Some("chrome.exe"), false, true, at(1100)), Now::Known(None, at(100)), "nobody guesses");
        b.heard(1, "chrome.exe", Some((Page::Shown(Shown::Private), None)));
        assert_eq!(b.now(Some("chrome.exe"), false, false, at(2000)), Now::Known(Some(Shown::Private), at(2000)));
        // The doubt of an earlier window must not date the next one back.
        b.heard(1, "chrome.exe", Some(elsewhere()));
        b.now(Some("chrome.exe"), false, false, at(3000));
        b.starts_anew();
        assert_eq!(b.now(Some("chrome.exe"), false, true, at(9000)), Now::Unsure);
    }

    #[test]
    fn an_old_answer_is_not_used_for_another_window() {
        let mut b = Browsers::default();
        b.heard(1, "chrome.exe", Some(site("a.org")));
        b.heard(2, "firefox.exe", Some(site("b.org")));
        assert_eq!(b.came_to_front("Chrome.exe"), [1]);
        assert_eq!(b.now(Some("chrome.exe"), false, false, at(1)), Now::Unsure);
        assert_eq!(b.now(Some("firefox.exe"), false, false, at(2)), known("b.org", 2));
        assert!(b.came_to_front("code.exe").is_empty());
    }

    #[test]
    fn several_profiles_and_browsers() {
        let mut b = Browsers::default();
        b.heard(1, "chrome.exe", Some(elsewhere()));
        b.heard(2, "chrome.exe", Some(site("work.org")));
        b.heard(3, "firefox.exe", Some(site("c.org")));
        assert_eq!(b.now(Some("chrome.exe"), false, false, at(1)), known("work.org", 1));
        assert_eq!(b.relays(), [1, 2, 3]);
        assert_eq!(names(&b), ["chrome.exe", "firefox.exe"]);
        assert!(b.gone(2) && !b.gone(2));
        assert_eq!(b.now(Some("chrome.exe"), false, false, at(2)), Now::Unsure);
        assert!(b.check(|w| w == 3));
        assert_eq!(names(&b), ["firefox.exe"]);
    }

    #[test]
    fn whether_private_windows_can_be_seen() {
        let mut b = Browsers::default();
        assert!(!b.allows(1, true), "nobody is there");
        for (window, exe) in [(1, "chrome.exe"), (2, "chrome.exe"), (3, "firefox.exe")] {
            b.heard(window, exe, None);
        }
        let private = |b: &Browsers| b.connected().into_iter().map(|c| c.private).collect::<Vec<_>>();
        assert_eq!(private(&b), [None, None]);
        assert!(b.allows(1, true) && !b.allows(1, true));
        assert_eq!(private(&b), [None, None], "the other profile has not said it");
        assert!(b.allows(2, false) && b.allows(3, true));
        assert_eq!(private(&b), [Some(false), Some(true)]);
        assert!(b.allows(2, true));
        assert_eq!(private(&b), [Some(true), Some(true)]);
    }

    #[test]
    fn firefox_marks_a_private_window_without_any_extension() {
        let mut b = Browsers::default();
        assert_eq!(b.now(Some("firefox.exe"), true, false, at(1)), Now::Known(Some(Shown::Private), at(1)));
        assert_eq!(b.now(Some("firefox.exe"), false, false, at(2)), Now::Known(None, at(2)));
        b.is_private(100);
        assert!(!b.check(|w| w == 100) && b.site_in(100) == Some("private:windows"));
        b.keep_windows(|w| w != 100);
        assert_eq!(b.site_in(100), None);
    }

    #[test]
    fn what_a_browser_has_shown_last() {
        let mut b = Browsers::default();
        b.heard(1, "chrome.exe", Some(site("a.org")));
        b.heard(1, "chrome.exe", Some(elsewhere()));
        b.came_to_front("chrome.exe");
        assert_eq!(b.said(1), Some(&Shown::Site("a.org".into())), "its own small window is open");
        b.heard(1, "chrome.exe", Some((Page::Nothing, None)));
        assert_eq!([b.said(1), b.said(2)], [None, None]);
    }

    #[test]
    fn a_window_with_a_page_of_the_browser_is_known_too() {
        let mut b = Browsers::default();
        b.heard(1, "chrome.exe", Some((Page::Shown(Shown::Page("wallet".into())), Some(4))));
        b.is_shown_in(100, "chrome.exe");
        assert_eq!(b.site_in(100), Some("page:wallet"));
        b.left(1, 4);
        assert_eq!(b.site_in(100), None);
    }
}
