//! What the browsers with the extension show.

use countlet_core::{
    browser::{Page, Shown},
    usage::Stamp,
};

/// A browser tells a little later than Windows that its window is in front.
pub const SETTLE_MS: u32 = 1000;

struct Relay {
    window: isize,
    exe: String,
    page: Page,
    /// What the browser calls the window with this page.
    number: Option<u32>,
}

/// A window of a browser that showed a website when it was last in front.
struct Tab {
    window: isize,
    relay: isize,
    number: Option<u32>,
    site: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Now {
    /// What to save, or nothing, since then.
    Known(Option<Shown>, Stamp),
    /// None of the windows that the extension can see is in front. If that stays, it is a private one.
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
            if let Some(page) = page {
                (r.page, r.number) = page;
            }
            return false;
        }
        let (page, number) = page.unwrap_or((Page::Elsewhere, None));
        self.relays.push(Relay { window, exe: exe.into(), page, number });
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

    /// The connected programs, each once.
    pub fn names(&self) -> Vec<String> {
        let mut all: Vec<_> = self.relays.iter().map(|r| r.exe.clone()).collect();
        all.sort();
        all.dedup();
        all
    }

    /// What `exe`, which is in front, shows. `settled`: a moment has passed since it was last unsure,
    /// and a window of this program really is in front.
    pub fn now(&mut self, exe: Option<&str>, settled: bool, at: Stamp) -> Now {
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
            None if settled && self.unsure.is_some() => Now::Known(Some(Shown::Private), self.unsure.unwrap_or(at)),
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
        let telling = self.relays.iter().find(|r| r.exe.eq_ignore_ascii_case(exe) && r.page != Page::Elsewhere);
        let Some(r) = telling else { return };
        // The browser gives each number to one window only.
        self.tabs.retain(|t| t.window != window && !(t.relay == r.window && t.number.is_some() && t.number == r.number));
        if let Page::Shown(Shown::Site(site)) = &r.page {
            self.tabs.push(Tab { window, relay: r.window, number: r.number, site: site.clone() });
        }
    }

    /// Another tab is open now in a window that may be in the background.
    pub fn left(&mut self, relay: isize, number: u32) {
        self.tabs.retain(|t| (t.relay, t.number) != (relay, Some(number)));
    }

    /// The website in a window, also in the background.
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
        assert_eq!(b.now(Some("chrome.exe"), false, at(1)), Now::Known(None, at(1)), "no extension");
        assert!(b.heard(1, "chrome.exe", Some(site("a.org"))));
        assert!(!b.heard(1, "chrome.exe", Some(site("b.org"))));
        assert_eq!(b.now(Some("Chrome.exe"), false, at(2)), known("b.org", 2));
        assert_eq!(b.now(Some("code.exe"), false, at(3)), Now::Known(None, at(3)));
        assert_eq!(b.now(None, false, at(3)), Now::Known(None, at(3)));
        b.heard(1, "chrome.exe", None);
        assert_eq!(b.now(Some("chrome.exe"), false, at(4)), known("b.org", 4), "a question changes nothing");
        b.heard(1, "chrome.exe", Some((Page::Nothing, None)));
        assert_eq!(b.now(Some("chrome.exe"), false, at(5)), Now::Known(None, at(5)));
    }

    #[test]
    fn a_window_that_no_extension_sees_counts_as_private_after_a_moment() {
        let mut b = Browsers::default();
        b.heard(1, "chrome.exe", Some(elsewhere()));
        assert_eq!(b.now(Some("chrome.exe"), false, at(100)), Now::Unsure);
        assert_eq!(b.now(Some("chrome.exe"), false, at(600)), Now::Unsure);
        assert_eq!(b.now(Some("chrome.exe"), true, at(1100)), Now::Known(Some(Shown::Private), at(100)));
        b.heard(1, "chrome.exe", Some(site("a.org")));
        assert_eq!(b.now(Some("chrome.exe"), false, at(2000)), known("a.org", 2000));
        // The doubt of an earlier window must not date the next one back.
        b.heard(1, "chrome.exe", Some(elsewhere()));
        b.now(Some("chrome.exe"), false, at(3000));
        b.starts_anew();
        assert_eq!(b.now(Some("chrome.exe"), true, at(9000)), Now::Unsure);
    }

    #[test]
    fn an_old_answer_is_not_used_for_another_window() {
        let mut b = Browsers::default();
        b.heard(1, "chrome.exe", Some(site("a.org")));
        b.heard(2, "firefox.exe", Some(site("b.org")));
        assert_eq!(b.came_to_front("Chrome.exe"), [1]);
        assert_eq!(b.now(Some("chrome.exe"), false, at(1)), Now::Unsure);
        assert_eq!(b.now(Some("firefox.exe"), false, at(2)), known("b.org", 2));
        assert!(b.came_to_front("code.exe").is_empty());
    }

    #[test]
    fn several_profiles_and_browsers() {
        let mut b = Browsers::default();
        b.heard(1, "chrome.exe", Some(elsewhere()));
        b.heard(2, "chrome.exe", Some(site("work.org")));
        b.heard(3, "firefox.exe", Some(site("c.org")));
        assert_eq!(b.now(Some("chrome.exe"), false, at(1)), known("work.org", 1));
        assert_eq!(b.relays(), [1, 2, 3]);
        assert_eq!(b.names(), ["chrome.exe", "firefox.exe"]);
        assert!(b.gone(2) && !b.gone(2));
        assert_eq!(b.now(Some("chrome.exe"), false, at(2)), Now::Unsure);
        assert!(b.check(|w| w == 3));
        assert_eq!(b.names(), ["firefox.exe"]);
    }
}
