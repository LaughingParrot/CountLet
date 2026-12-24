//! What the browser extension and CountLet tell each other. The site passes, and of the rest of an address only a
//! beginning that the user has named in CountLet.

use serde::{Deserialize, Serialize};

/// The name under which browsers find CountLet.
pub const HOST: &str = "com.countlet.host";
/// Follows from the key in the extension's manifest.
pub const CHROMIUM_ID: &str = "ngoadgaeicjpgflofdgdfhkpfbeoempe";
pub const FIREFOX_ID: &str = "countlet@countlet.app";
/// No message of the extension is longer.
pub const LONGEST_MESSAGE: usize = 4096;
const LONGEST_SITE: usize = 253;
/// Of the part after the site in an address that the user has named.
const LONGEST_PATH: usize = 400;

/// What the browser window in front shows.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Shown {
    /// Such as `video.example`, or `video.example/shorts` if the user has named that part of it.
    Site(String),
    /// A private window. Nothing is known of what is in it.
    Private,
}

impl Shown {
    /// Without the part of the site.
    pub fn whole(&self) -> Shown {
        match self {
            Shown::Site(name) => Shown::Site(host(name).to_owned()),
            Shown::Private => Shown::Private,
        }
    }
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
    /// The page in front, and the number that the browser gives to its window.
    Page(Page, Option<u32>),
    /// This window no longer shows the site that was told for it. It need not be in front.
    Left(u32),
}

/// What the extension needs to know to do its part. It compares addresses by itself.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wishes {
    /// Parts of sites that the user has named, such as `video.example/shorts`.
    pub parts: Vec<String>,
    /// The sites under a pause screen. Their tabs are muted.
    pub quiet: Vec<String>,
}

impl Wishes {
    /// Any program could send this, so everything that is no address is left out.
    pub fn parse(bytes: &[u8]) -> Option<Wishes> {
        let raw: Wishes = serde_json::from_slice(bytes).ok()?;
        let fine = |all: Vec<String>| all.into_iter().filter(|a| typed_address(a).as_ref() == Some(a)).collect();
        Some(Wishes { parts: fine(raw.parts), quiet: fine(raw.quiet) })
    }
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

    /// With the wishes if there are any that the extension may hear.
    pub fn text(self, wishes: &Wishes) -> String {
        let mut text = serde_json::to_value(self).unwrap_or_default();
        if self.running && self.sites {
            text["parts"] = wishes.parts.clone().into();
            text["quiet"] = wishes.quiet.clone().into();
        }
        text.to_string()
    }
}

#[derive(Deserialize)]
#[serde(tag = "is", rename_all = "lowercase", deny_unknown_fields)]
enum Raw {
    Ask {},
    Elsewhere {},
    Nothing {},
    Private {},
    Site {
        site: String,
        path: Option<String>,
        window: Option<u32>,
    },
    Left { window: u32 },
}

impl Message {
    /// Anything unexpected is refused as a whole.
    pub fn parse(bytes: &[u8]) -> Option<Message> {
        if bytes.len() > LONGEST_MESSAGE {
            return None;
        }
        Some(match serde_json::from_slice(bytes).ok()? {
            Raw::Ask {} => Message::Ask,
            Raw::Elsewhere {} => Message::Page(Page::Elsewhere, None),
            Raw::Nothing {} => Message::Page(Page::Nothing, None),
            Raw::Private {} => Message::Page(Page::Shown(Shown::Private), None),
            Raw::Site { site, path, window } => {
                let rest = match path {
                    Some(p) => format!("/{}", self::path(&p).filter(|rest| p == format!("/{rest}"))?),
                    None => String::new(),
                };
                Message::Page(Page::Shown(Shown::Site(self::site(&site)? + &rest)), window)
            }
            Raw::Left { window } => Message::Left(window),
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

/// The rest of an address in the form in which it is compared, without the slashes at its ends.
fn path(text: &str) -> Option<String> {
    let text = text.split(['?', '#']).next()?.to_lowercase();
    let parts: Vec<_> = text.split('/').filter(|p| !p.is_empty()).collect();
    let whole = parts.join("/");
    (whole.len() <= LONGEST_PATH && !whole.chars().any(|c| c.is_whitespace() || c.is_control())).then_some(whole)
}

/// An address as the user types it: its site, and the part of it that is meant, if any. What follows ? or # does
/// not count.
pub fn typed_address(text: &str) -> Option<String> {
    let site = typed_site(text)?;
    let text = text.trim();
    let rest = text.split_once("://").map_or(text, |(_, rest)| rest);
    let path = path(rest.split(['?', '#']).next()?.split_once('/').map_or("", |(_, p)| p))?;
    Some(if path.is_empty() { site } else { format!("{site}/{path}") })
}

/// What a browser calls its private windows, and its own short name.
const PRIVATE: [(&str, &str, &str); 7] = [
    ("chrome.exe", "Incognito", "Chrome"),
    ("chromium.exe", "Incognito", "Chromium"),
    ("msedge.exe", "InPrivate", "Edge"),
    ("firefox.exe", "Private Window", "Firefox"),
    ("brave.exe", "Private Window", "Brave"),
    ("opera.exe", "Private Window", "Opera"),
    ("vivaldi.exe", "Private Window", "Vivaldi"),
];

/// Whether this is a browser that CountLet knows.
pub fn is_browser(exe: &str) -> bool {
    PRIVATE.iter().any(|(e, ..)| e.eq_ignore_ascii_case(exe))
}

/// "Incognito (Chrome)". `name` is the usual name of the app.
pub fn private_name(exe: &str, name: &str) -> String {
    let known = PRIVATE.iter().find(|(e, ..)| e.eq_ignore_ascii_case(exe));
    let (window, browser) = known.map_or(("Private Window", name), |(_, window, browser)| (*window, *browser));
    format!("{window} ({browser})")
}

/// Whether Windows itself shows that a window is private: Firefox gives it a taskbar group of its own, and Edge
/// writes it into the title in every language. The title is looked at and forgotten.
pub fn marks_private(exe: &str, title: &str, group: &str) -> bool {
    match exe.to_lowercase().as_str() {
        "firefox.exe" => group.ends_with(";PrivateBrowsingAUMID"),
        "msedge.exe" => title.contains("[InPrivate]"),
        _ => false,
    }
}

/// The site of an address that may hold more than that.
pub fn host(address: &str) -> &str {
    address.split('/').next().unwrap_or(address)
}

/// Whether `name` is `address` itself or lies below it: `mail.site.example` and `site.example/images` lie below
/// `site.example`, and `site.example/images/a` lies below `site.example/images`.
pub fn is_within(name: &str, address: &str) -> bool {
    let ((site, path), (wide, start)) = (split(name), split(address));
    site.strip_suffix(wide).is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
        && path.strip_prefix(start).is_some_and(|rest| start.is_empty() || rest.is_empty() || rest.starts_with('/'))
}

fn split(address: &str) -> (&str, &str) {
    address.split_once('/').unwrap_or((address, ""))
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

/// Browsers go by their file names here.
pub fn title(exe: &str) -> String {
    let known = [
        ("chrome.exe", "Google Chrome"),
        ("msedge.exe", "Microsoft Edge"),
        ("brave.exe", "Brave"),
        ("vivaldi.exe", "Vivaldi"),
        ("opera.exe", "Opera"),
        ("chromium.exe", "Chromium"),
        ("firefox.exe", "Firefox"),
    ];
    let name = known.iter().find(|(e, _)| e.eq_ignore_ascii_case(exe)).map(|(_, name)| *name);
    name.unwrap_or(exe.trim_end_matches(".exe")).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_windows_have_the_name_that_their_browser_gives_them() {
        assert_eq!(private_name("Chrome.exe", "Google Chrome"), "Incognito (Chrome)");
        assert_eq!(private_name("firefox.exe", ""), "Private Window (Firefox)");
        assert_eq!(private_name("new.exe", "New Browser"), "Private Window (New Browser)");
        assert!(is_browser("MSEDGE.exe") && !is_browser("notepad.exe"));
    }

    #[test]
    fn browsers_have_their_full_names() {
        assert_eq!(title("MSEdge.exe"), "Microsoft Edge");
        assert_eq!(title("unknown.exe"), "unknown");
    }

    #[test]
    fn windows_shows_some_private_windows_by_itself() {
        for (exe, title, group, private) in [
            ("firefox.exe", "", "308046B0AF4A39CB;PrivateBrowsingAUMID", true),
            ("firefox.exe", "a page about [InPrivate]", "308046B0AF4A39CB", false),
            ("msedge.exe", "Neuer Tab - [InPrivate] - Microsoft\u{200b} Edge", "MSEdge", true),
            ("msedge.exe", "New tab - Profile 1 - Microsoft\u{200b} Edge", "MSEdge", false),
            ("chrome.exe", "[InPrivate]", "Chrome;PrivateBrowsingAUMID", false),
            ("notepad.exe", "[InPrivate]", ";PrivateBrowsingAUMID", false),
        ] {
            assert_eq!(marks_private(exe, title, group), private, "{exe} {title}");
        }
    }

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
    fn typed_addresses() {
        for (text, want) in [
            ("https://www.Video.example/Shorts/", Some("video.example/shorts")),
            ("video.example//a//b?v=1#c", Some("video.example/a/b")),
            ("video.example/?q=secret", Some("video.example")),
            ("video.example?q=/secret", Some("video.example")),
            ("me:pw@example.org:8080/a", Some("example.org/a")),
            ("video.example/a b", None),
            ("video", None),
            ("", None),
        ] {
            assert_eq!(typed_address(text).as_deref(), want, "{text}");
        }
        assert_eq!(typed_address(&format!("a.b/{}", "x".repeat(401))), None);
        assert_eq!((host("a.b/c/d"), host("a.b")), ("a.b", "a.b"));
    }

    #[test]
    fn what_lies_below_an_address() {
        for (name, address) in [
            ("a.example", "a.example"),
            ("mail.a.example", "a.example"),
            ("a.example/images", "a.example"),
            ("a.example/images", "a.example/images"),
            ("m.a.example/images/a", "a.example/images"),
        ] {
            assert!(is_within(name, address), "{name} {address}");
        }
        for (name, address) in [
            ("nota.example", "a.example"),
            ("a.example", "mail.a.example"),
            ("a.example", "a.example/images"),
            ("a.example/images2", "a.example/images"),
            ("a.example/x/images", "a.example/images"),
        ] {
            assert!(!is_within(name, address), "{name} {address}");
        }
    }

    #[test]
    fn wishes_reach_only_an_extension_that_may_send_sites() {
        let w = Wishes { parts: vec!["a.org/b".into()], quiet: vec!["c.org".into()] };
        let on = State { running: true, sites: true, private: false };
        let text: serde_json::Value = serde_json::from_str(&on.text(&w)).unwrap();
        assert_eq!((&text["parts"][0], &text["quiet"][0]), (&"a.org/b".into(), &"c.org".into()));
        assert!(!State { sites: false, ..on }.text(&w).contains("a.org"));
        let there = Wishes::parse(&serde_json::to_vec(&w).unwrap());
        assert_eq!(there, Some(w));
        let odd = Wishes::parse(br#"{"parts":["a.org/b","https://a.org/c","x","a.org/D"],"quiet":[""]}"#).unwrap();
        assert_eq!(odd, Wishes { parts: vec!["a.org/b".into()], quiet: vec![] });
        for bad in [&b"1"[..], b"", br#"{"parts":[]}"#, br#"{"parts":[],"quiet":[],"x":1}"#] {
            assert_eq!(Wishes::parse(bad), None);
        }
    }

    #[test]
    fn messages() {
        let parse = |t: &str| Message::parse(t.as_bytes());
        assert_eq!(parse(r#"{"is":"ask"}"#), Some(Message::Ask));
        assert_eq!(parse(r#"{"is":"nothing"}"#), Some(Message::Page(Page::Nothing, None)));
        assert_eq!(parse(r#"{"is":"elsewhere"}"#), Some(Message::Page(Page::Elsewhere, None)));
        assert_eq!(parse(r#"{"is":"private"}"#), Some(Message::Page(Page::Shown(Shown::Private), None)));
        let site = |name: &str, window| Some(Message::Page(Page::Shown(Shown::Site(name.into())), window));
        assert_eq!(parse(r#"{"is":"site","site":"www.a.org"}"#), site("a.org", None));
        assert_eq!(parse(r#"{"is":"site","site":"m.a.org","path":"/b/c","window":7}"#), site("m.a.org/b/c", Some(7)));
        assert_eq!(parse(r#"{"is":"left","window":7}"#), Some(Message::Left(7)));
        let long = format!(r#"{{"is":"site","site":"{}"}}"#, "a".repeat(5000));
        for bad in [
            "", "1", "{}", r#"{"is":"site"}"#, r#"{"is":"else"}"#, &long,
            // A whole address must never get through, not even beside the site.
            r#"{"is":"site","site":"https://a.org/secret"}"#,
            r#"{"is":"site","site":"a.org","url":"https://a.org/secret"}"#,
            r#"{"is":"private","site":"a.org"}"#,
            r#"{"is":"site","site":"a.org","path":"/b?q=secret"}"#,
            r#"{"is":"site","site":"a.org","path":"b"}"#,
            r#"{"is":"site","site":"a.org","window":-1}"#,
            r#"{"is":"left"}"#,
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
        assert_eq!(State::default().text(&Wishes::default()), r#"{"private":false,"running":false,"sites":false}"#);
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
