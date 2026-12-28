//! What the window of the browser extension asks, and what CountLet answers. CountLet stays the only place where usage
//! and lists are kept: the window shows an answer, and each of its buttons is a wish that CountLet checks first.

use crate::{
    around::{around, limit_for, Button, Deed, Here as Place},
    browser::{called, placed, Shown},
    pages::{category_name, MISCELLANEOUS},
    settings::{Settings, Tracks},
};
use serde::{Deserialize, Serialize};

/// What a button near the time changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum What {
    Tracking,
    Alerts,
    Limit,
    Call,
}

impl What {
    pub fn deed(self) -> Deed {
        match self {
            What::Tracking => Deed::Tracking,
            What::Alerts => Deed::Alerts,
            What::Limit => Deed::TimeLimit,
            What::Call => Deed::CallApp,
        }
    }
}

/// `name` is always one of `Shown::key`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "want", rename_all = "lowercase", deny_unknown_fields)]
pub enum Request {
    Here { name: String },
    /// All websites of today together.
    Day {},
    Press { name: String, what: What },
    /// Some more minutes after the limit.
    More { name: String },
    /// No limit until midnight.
    Free { name: String },
    /// Where the time of a page of the browser counts.
    Counts { name: String, category: String },
    /// Turns on usage tracking, and nothing else.
    Track {},
    /// Ends the freeze.
    Resume {},
    Websites {},
    Private { on: bool },
    /// Whether to ask where an unknown page of the browser counts.
    Pages { on: bool },
    /// Opens CountLet's settings.
    Open {},
}

impl Request {
    /// What it is about, if it is only about what is in front.
    pub fn name(&self) -> Option<&str> {
        match self {
            Request::Here { name } | Request::Press { name, .. } | Request::More { name } | Request::Free { name } | Request::Counts { name, .. } => {
                Some(name)
            }
            _ => None,
        }
    }
}

/// The number comes back with the answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Asked {
    pub id: u32,
    #[serde(rename = "do")]
    pub request: Request,
}

impl Asked {
    /// Any program could send this, so anything unexpected is refused as a whole.
    pub fn parse(bytes: &[u8]) -> Option<Asked> {
        let asked: Asked = serde_json::from_slice(bytes).ok()?;
        let named = asked.request.name().is_none_or(|n| Shown::from_key(n).is_some());
        let placed = match &asked.request {
            Request::Counts { name, category } => {
                matches!(Shown::from_key(name), Some(Shown::Page(_))) && category_name(category).as_ref() == Some(category)
            }
            _ => true,
        };
        (named && placed).then_some(asked)
    }
}

/// One of the buttons.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tile {
    pub on: bool,
    pub usable: bool,
    /// Below its symbol.
    pub text: String,
    /// For the mouse on it and for screen readers.
    pub name: String,
}

impl Tile {
    fn new(b: &Button) -> Tile {
        let state = b.name.rsplit_once(": ").map_or("", |(_, state)| state);
        let text = match state {
            _ if !b.usable && b.deed == Deed::TimeLimit => "–".into(),
            _ if !b.usable => "Off".into(),
            "off" if b.deed == Deed::TimeLimit => "None".into(),
            "off" => "Off".into(),
            "on" => "On".into(),
            time => time.to_owned(),
        };
        Tile { on: b.on, usable: b.usable, text, name: b.name.clone() }
    }
}

/// The daily limit that ends first for what is in front.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bound {
    /// Milliseconds of today.
    pub spent: i64,
    /// Where it is reached, with the minutes that the user has added.
    pub at: i64,
    /// What it is for, if that is more than what is in front.
    pub of: Option<String>,
    /// No limit until midnight.
    pub free: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Here {
    pub name: String,
    pub title: String,
    /// Today's time and visits, unless it is not tracked.
    pub ms: Option<i64>,
    pub visits: u32,
    pub limit: Option<Bound>,
    pub tracking: Tile,
    pub alerts: Tile,
    pub time_limit: Tile,
    /// Only for a website.
    pub call: Option<Tile>,
    /// Only for a page of the browser.
    pub counts_as: Option<String>,
    /// Why a button has changed nothing.
    pub note: Option<String>,
}

/// What usage tracking knows of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Times {
    pub ms: i64,
    pub visits: u32,
    /// Of its limit: what was spent, and where it is reached.
    pub limit: Option<(i64, i64)>,
}

/// `name` is in front in the browser `exe`.
pub fn here(s: &Settings, exe: &str, name: &str, t: &Times, now: i64) -> Here {
    let shown = Shown::from_key(name);
    // Without usage tracking nobody has said which browser it is.
    let exe = if exe.is_empty() { "browser.exe" } else { exe };
    let place = Place { exe: exe.into(), title: String::new(), site: Some(name.into()), ..Default::default() };
    let all = around(s, &place, now).here;
    let tile = |d: Deed| all.iter().find(|b| b.deed == d).map(Tile::new);
    let empty = || Tile { on: false, usable: false, text: "Off".into(), name: String::new() };
    let tracking = tile(Deed::Tracking).unwrap_or_else(empty);
    let time_limit = tile(Deed::TimeLimit).unwrap_or_else(empty);
    let bound = limit_for(s, true, &placed(name, exe)).filter(|_| time_limit.usable).zip(t.limit).map(|(l, (spent, at))| Bound {
        spent,
        at,
        of: (l.name != name).then(|| called(&l.name)),
        free: l.is_free(now),
    });
    Here {
        name: name.into(),
        title: called(name),
        ms: tracking.on.then_some(t.ms),
        visits: t.visits,
        limit: bound,
        alerts: tile(Deed::Alerts).unwrap_or_else(empty),
        call: tile(Deed::CallApp).filter(|_| matches!(shown, Some(Shown::Site(_)))),
        counts_as: match &shown {
            Some(Shown::Page(word)) => {
                Some(s.usage.pages.category(word).filter(|c| !c.is_empty()).unwrap_or(MISCELLANEOUS).to_owned())
            }
            _ => None,
        },
        tracking,
        time_limit,
        note: None,
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Day {
    /// All websites together.
    pub ms: i64,
    /// Those with the most time.
    pub sites: Vec<(String, i64)>,
}

impl Day {
    pub const SITES: usize = 5;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Answer {
    Here(Box<Here>),
    Day(Day),
    Done {},
    /// This is not in front in that browser any more, or CountLet may not know it.
    Gone {},
    /// CountLet is not open.
    Closed {},
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reply {
    pub id: u32,
    pub answer: Answer,
}

/// The website of an AI chat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Chat {
    pub name: String,
    pub site: String,
}

/// How CountLet stands. Every connected browser hears it whenever it changes, and nothing of it is about the user's
/// time. The extension compares the lists by itself, so no name has to leave the browser for them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Status {
    /// Of CountLet.
    pub version: String,
    pub tracking: bool,
    /// "until 7:45 PM", while Do not disturb has turned tracking off.
    pub until: Option<String>,
    /// The same while CountLet is frozen.
    pub frozen: Option<String>,
    pub websites: bool,
    pub private: bool,
    /// Whether to ask about unknown pages of the browser.
    pub pages: bool,
    pub categories: Vec<String>,
    /// The websites that the user calls with.
    pub calls: Vec<String>,
    pub in_call: bool,
    /// The AI chats that usage can be added to.
    pub chats: Vec<Chat>,
}

impl Status {
    /// `until` writes a pause for the user.
    pub fn new(version: &str, s: &Settings, now: i64, in_call: bool, until: impl Fn(crate::settings::Pause) -> String) -> Status {
        let tracks = s.tracks(now);
        let categories = [MISCELLANEOUS.to_owned()].into_iter().chain(s.usage.pages.categories()).collect();
        Status {
            version: version.into(),
            tracking: tracks == Tracks::On,
            until: if let Tracks::Off(Some(p)) = tracks { Some(until(p)) } else { None },
            frozen: s.frozen_until.filter(|p| p.lasts(now)).map(until),
            websites: s.usage.sites,
            private: s.usage.private,
            pages: s.usage.pages.asks,
            categories,
            calls: s.health.calls.all(true),
            in_call,
            chats: if s.usage.ai.on { s.usage.chats.open() } else { Vec::new() },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        around::press,
        browser::PRIVATE_KEY,
        settings::{Limit, Pause},
    };

    fn all_on() -> Settings {
        let mut s = Settings::default();
        (s.usage.on, s.usage.sites, s.usage.private, s.health.on) = (true, true, true, true);
        s
    }

    const T: Times = Times { ms: 60_000, visits: 3, limit: None };

    #[test]
    fn only_what_is_expected_is_read() {
        let read = |text: &str| Asked::parse(text.as_bytes()).map(|a| a.request);
        let name = "a.org".to_owned();
        assert_eq!(read(r#"{"id":1,"do":{"want":"here","name":"a.org"}}"#), Some(Request::Here { name: name.clone() }));
        assert_eq!(read(r#"{"id":1,"do":{"want":"press","name":"a.org","what":"limit"}}"#), Some(Request::Press { name, what: What::Limit }));
        assert!(read(r#"{"id":1,"do":{"want":"counts","name":"page:wallet","category":"Money"}}"#).is_some());
        for bad in [
            r#"{"id":1,"do":{"want":"here","name":"https://a.org/secret"}}"#,
            r#"{"id":1,"do":{"want":"here","name":"a.org","more":1}}"#,
            r#"{"id":1,"do":{"want":"counts","name":"a.org","category":"Money"}}"#,
            r#"{"id":1,"do":{"want":"counts","name":"page:wallet","category":" "}}"#,
            r#"{"id":1,"do":{"want":"delete"}}"#,
            r#"{"do":{"want":"day"}}"#,
            r#"{"id":-1,"do":{"want":"day"}}"#,
            "",
        ] {
            assert_eq!(read(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_website_has_four_buttons() {
        let mut s = all_on();
        let h = here(&s, "chrome.exe", "a.org", &T, 0);
        let texts = |h: &Here| [&h.tracking, &h.alerts, &h.time_limit].map(|t| (t.on, t.usable, t.text.clone()));
        assert_eq!((h.title.as_str(), h.ms, h.visits, h.counts_as.clone()), ("a.org", Some(60_000), 3, None));
        assert_eq!(texts(&h), [(true, true, "On".into()), (true, true, "On".into()), (false, true, "None".into())]);
        assert_eq!(h.call.map(|t| t.text), Some("Off".into()));
        s.health.set_limit(Limit { site: true, name: "a.org".into(), title: "a.org".into(), mins: 90, ..Default::default() });
        let h = here(&s, "chrome.exe", "a.org", &Times { limit: Some((60_000, 5_400_000)), ..T }, 0);
        assert_eq!(h.time_limit.text, "1 h 30 min");
        assert_eq!(h.limit, Some(Bound { spent: 60_000, at: 5_400_000, of: None, free: false }));
        let h = here(&s, "chrome.exe", "mail.a.org", &Times { limit: Some((60_000, 5_400_000)), ..T }, 0);
        assert_eq!(h.limit.and_then(|l| l.of), Some("a.org".into()));
        s.usage.hidden_sites.add("a.org");
        let h = here(&s, "chrome.exe", "a.org", &T, 0);
        assert_eq!((h.ms, h.limit.clone()), (None, None));
        assert_eq!(texts(&h), [(false, true, "Off".into()), (false, false, "Off".into()), (false, false, "–".into())]);
    }

    #[test]
    fn a_page_of_the_browser_and_a_private_window_have_no_call() {
        let mut s = all_on();
        let h = here(&s, "chrome.exe", "page:wallet", &T, 0);
        assert_eq!((h.title.as_str(), h.call.clone(), h.counts_as.as_deref()), ("Wallet page", None, Some("Miscellaneous")));
        s.usage.pages.put("wallet", "Money");
        assert_eq!(here(&s, "chrome.exe", "page:wallet", &T, 0).counts_as.as_deref(), Some("Money"));
        assert_eq!(here(&s, "chrome.exe", "page:downloads", &T, 0).counts_as.as_deref(), Some("Downloads"));
        let h = here(&s, "chrome.exe", PRIVATE_KEY, &T, 0);
        assert_eq!((h.title.as_str(), h.call, h.counts_as), ("Private browsing", None, None));
    }

    #[test]
    fn the_buttons_are_those_of_the_panel() {
        for what in [What::Tracking, What::Alerts, What::Limit, What::Call] {
            let mut s = all_on();
            let place = Place { exe: "browser.exe".into(), site: Some("a.org".into()), ..Default::default() };
            let before = here(&s, "chrome.exe", "a.org", &T, 0);
            assert!(press(&mut s, what.deed(), &place, 0));
            assert_ne!(here(&s, "chrome.exe", "a.org", &T, 0), before, "{what:?}");
        }
    }

    #[test]
    fn an_answer_comes_over_as_it_was() {
        let s = all_on();
        for answer in [Answer::Here(Box::new(here(&s, "chrome.exe", "a.org", &T, 0))), Answer::Day(Day { ms: 5, sites: vec![("a.org".into(), 5)] }), Answer::Gone {}] {
            let r = Reply { id: 7, answer };
            assert_eq!(serde_json::from_str::<Reply>(&serde_json::to_string(&r).unwrap()).unwrap(), r);
        }
    }

    #[test]
    fn the_status_tells_no_time_of_the_user() {
        let mut s = all_on();
        let status = |s: &Settings| Status::new("1", s, 10, false, |p| if p == Pause::Restart { "until restart".into() } else { "until 4:30 PM".into() });
        assert!(status(&s).tracking && status(&s).chats.is_empty() && status(&s).calls.contains(&"meet.google.com".to_owned()));
        s.usage.ai.on = true;
        assert!(status(&s).chats.iter().any(|c| c.site == "claude.ai"));
        s.health.pause(Some(Pause::Until(99)));
        s.health.stops_tracking = true;
        assert_eq!((status(&s).tracking, status(&s).until), (false, Some("until 4:30 PM".into())));
        s.frozen_until = Some(Pause::Restart);
        assert_eq!(status(&s).frozen.as_deref(), Some("until restart"));
        s.health.pause(None);
        s.usage.on = false;
        assert_eq!((status(&s).tracking, status(&s).until), (false, None));
    }
}
