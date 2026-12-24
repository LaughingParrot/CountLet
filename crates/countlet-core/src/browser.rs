//! What the browser extension and CountLet tell each other. Only the site ever passes, never an address.

use serde::{Deserialize, Serialize};

/// The name under which browsers find CountLet.
pub const HOST: &str = "com.countlet.host";
/// Follows from the key in the extension's manifest.
pub const CHROMIUM_ID: &str = "ngoadgaeicjpgflofdgdfhkpfbeoempe";
pub const FIREFOX_ID: &str = "countlet@countlet.app";
/// No message of the extension is longer.
pub const LONGEST_MESSAGE: usize = 4096;
const LONGEST_SITE: usize = 253;

/// What the browser window in front shows.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Shown {
    Site(String),
    /// A private window, or one of which CountLet cannot tell.
    Private,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Page {
    /// None of the windows that the extension can see is in front.
    Elsewhere,
    /// An empty tab, or a page of the browser itself.
    Nothing,
    Shown(Shown),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// The extension wants to know what it may send.
    Ask,
    Page(Page),
}

/// What the extension may send.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct State {
    /// CountLet is open.
    pub running: bool,
    pub sites: bool,
    pub private: bool,
}

impl State {
    /// For the answer to a Windows message. Never 0, which means that nobody answered.
    pub fn number(self) -> u32 {
        8 | u32::from(self.running) | u32::from(self.sites) << 1 | u32::from(self.private) << 2
    }

    pub fn from_number(n: u32) -> Option<State> {
        (n & !7 == 8).then_some(State { running: n & 1 != 0, sites: n & 2 != 0, private: n & 4 != 0 })
    }

    pub fn text(self) -> String {
        serde_json::to_string(&self).unwrap_or_default()
    }
}

#[derive(Deserialize)]
#[serde(tag = "is", rename_all = "lowercase", deny_unknown_fields)]
enum Raw {
    Ask {},
    Elsewhere {},
    Nothing {},
    Private {},
    Site { site: String },
}

impl Message {
    /// Anything unexpected is refused as a whole.
    pub fn parse(bytes: &[u8]) -> Option<Message> {
        if bytes.len() > LONGEST_MESSAGE {
            return None;
        }
        Some(match serde_json::from_slice(bytes).ok()? {
            Raw::Ask {} => Message::Ask,
            Raw::Elsewhere {} => Message::Page(Page::Elsewhere),
            Raw::Nothing {} => Message::Page(Page::Nothing),
            Raw::Private {} => Message::Page(Page::Shown(Shown::Private)),
            Raw::Site { site } => Message::Page(Page::Shown(Shown::Site(self::site(&site)?))),
        })
    }
}

/// The name of a site as CountLet saves it, or nothing if the text is no plain site name.
pub fn site(text: &str) -> Option<String> {
    let text = text.trim().trim_end_matches('.').to_lowercase();
    let short = text.strip_prefix("www.").filter(|rest| rest.contains('.')).unwrap_or(&text);
    let is_fine = |c: char| c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | ':' | '[' | ']');
    // A colon belongs only to a bare number address.
    let colon = short.contains(':') && !(short.starts_with('[') && short.ends_with(']'));
    let whole = !short.is_empty() && !short.starts_with('.') && !short.contains("..");
    let ok = whole && short.len() <= LONGEST_SITE && short.chars().all(is_fine) && !colon;
    (ok && short.chars().any(char::is_alphanumeric)).then(|| short.to_owned())
}

/// A site as the user types it, perhaps with the rest of its address.
pub fn typed_site(text: &str) -> Option<String> {
    let text = text.trim();
    let rest = text.split_once("://").map_or(text, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#']).next()?;
    let host = host.rsplit('@').next()?;
    let host = match host.find(']') {
        Some(end) => &host[..=end],
        None => host.split(':').next()?,
    };
    site(host).filter(|s| s.contains('.') || s.contains(':') || s == "localhost")
}

/// Whether `name` is `site` itself or lies below it.
pub fn is_within(name: &str, site: &str) -> bool {
    name.strip_suffix(site).is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
}

/// Whether a browser started this program to talk to its extension.
pub fn is_call(args: &[String]) -> bool {
    match args {
        [first, ..] if first.trim_end_matches('/') == format!("chrome-extension://{CHROMIUM_ID}") => true,
        [_, id, ..] => id == FIREFOX_ID,
        _ => false,
    }
}

/// The file that tells browsers where CountLet is and which extension may start it.
pub fn manifest(exe: &str, firefox: bool) -> String {
    let (key, id) = if firefox {
        ("allowed_extensions", FIREFOX_ID.to_owned())
    } else {
        ("allowed_origins", format!("chrome-extension://{CHROMIUM_ID}/"))
    };
    serde_json::json!({ "name": HOST, "description": "CountLet usage tracking", "path": exe, "type": "stdio", key: [id] })
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn site_names() {
        for (text, want) in [
            ("github.com", "github.com"),
            ("www.YouTube.com", "youtube.com"),
            ("www.com", "www.com"),
            ("mail.google.com.", "mail.google.com"),
            ("localhost", "localhost"),
            ("münchen.de", "münchen.de"),
            ("[::1]", "[::1]"),
            ("10.0.0.1", "10.0.0.1"),
        ] {
            assert_eq!(site(text).as_deref(), Some(want));
        }
        let long = "a".repeat(254);
        for bad in ["", " ", "...", "..x", ".a.com", "a..com", "a/b", "https://a.com", "a.com?q=secret", "me@a.com", "a.com:80", "a b", "a\nb", "<b>", &long] {
            assert_eq!(site(bad), None, "{bad}");
        }
    }

    #[test]
    fn typed_sites() {
        for (text, want) in [
            ("reddit.com", Some("reddit.com")),
            (" https://www.reddit.com/r/all?x=1#y ", Some("reddit.com")),
            ("http://me:pw@example.org:8080/a", Some("example.org")),
            ("http://[::1]:80/", Some("[::1]")),
            ("localhost:3000", Some("localhost")),
            ("reddit", None),
            ("", None),
            ("https://", None),
        ] {
            assert_eq!(typed_site(text).as_deref(), want, "{text}");
        }
    }

    #[test]
    fn messages() {
        let parse = |t: &str| Message::parse(t.as_bytes());
        assert_eq!(parse(r#"{"is":"ask"}"#), Some(Message::Ask));
        assert_eq!(parse(r#"{"is":"nothing"}"#), Some(Message::Page(Page::Nothing)));
        assert_eq!(parse(r#"{"is":"elsewhere"}"#), Some(Message::Page(Page::Elsewhere)));
        assert_eq!(parse(r#"{"is":"private"}"#), Some(Message::Page(Page::Shown(Shown::Private))));
        let site = Message::Page(Page::Shown(Shown::Site("a.org".into())));
        assert_eq!(parse(r#"{"is":"site","site":"www.a.org"}"#), Some(site));
        let long = format!(r#"{{"is":"site","site":"{}"}}"#, "a".repeat(5000));
        for bad in [
            "", "1", "{}", r#"{"is":"site"}"#, r#"{"is":"else"}"#, &long,
            // A whole address must never get through, not even beside the site.
            r#"{"is":"site","site":"https://a.org/secret"}"#,
            r#"{"is":"site","site":"a.org","url":"https://a.org/secret"}"#,
            r#"{"is":"private","site":"a.org"}"#,
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn states_survive_the_way() {
        for n in 0..8 {
            let s = State { running: n & 1 != 0, sites: n & 2 != 0, private: n & 4 != 0 };
            assert_eq!(State::from_number(s.number()), Some(s));
        }
        assert_eq!([0, 1, 7, 16, u32::MAX].map(State::from_number), [None; 5]);
        assert_eq!(State::default().text(), r#"{"running":false,"sites":false,"private":false}"#);
    }

    #[test]
    fn only_the_right_extension_starts_the_link() {
        let call = |a: &[&str]| is_call(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert!(call(&["chrome-extension://ngoadgaeicjpgflofdgdfhkpfbeoempe/", "--parent-window=0"]));
        assert!(call(&["C:\\x\\firefox.json", "countlet@countlet.app"]));
        for no in [&[][..], &["--mcp"], &["chrome-extension://other/"], &["C:\\x.json", "other@x"]] {
            assert!(!call(no), "{no:?}");
        }
        let m: serde_json::Value = serde_json::from_str(&manifest(r"C:\a b\CountLet.exe", false)).unwrap();
        assert_eq!((m["path"].as_str(), m["type"].as_str()), (Some(r"C:\a b\CountLet.exe"), Some("stdio")));
        assert_eq!(m["allowed_origins"][0], format!("chrome-extension://{CHROMIUM_ID}/"));
        assert!(manifest("x", true).contains(r#""allowed_extensions":["countlet@countlet.app"]"#));
    }
}
