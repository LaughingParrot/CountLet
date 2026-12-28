//! What the browser extension and CountLet tell each other. The site passes, and of the rest of an address only a
//! beginning that the user has named in CountLet.

use crate::pages::is_word;
use serde::{Deserialize, Serialize};

/// The name under which browsers find CountLet.
pub const HOST: &str = "com.countlet.host";
/// Follows from the key in the extension's manifest.
pub const CHROMIUM_ID: &str = "ngoadgaeicjpgflofdgdfhkpfbeoempe";
/// A copy of the extension from a store has a name of its own. Every one that may start CountLet is listed here.
pub const CHROMIUM_IDS: &[&str] = &[CHROMIUM_ID];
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
    /// A page of the browser itself, by the first word of its address, such as `downloads`.
    Page(String),
    /// A private window. Nothing is known of what is in it.
    Private,
}

const PAGE_KEY: &str = "page:";
/// All private windows of all browsers together.
pub const PRIVATE_KEY: &str = "private:windows";
const PRIVATE: &str = "private:";

/// The browser in a name for the private windows of one browser only, see `private_in`.
fn private_browser(key: &str) -> Option<&str> {
    key.strip_prefix(PRIVATE).filter(|exe| exe.len() > 4 && exe.ends_with(".exe") && !exe.contains(['/', '\\', ':']))
}

/// The name for the private windows of this browser. A limit can hold for them alone.
pub fn private_in(exe: &str) -> String {
    format!("{PRIVATE}{}", exe.to_lowercase())
}

/// `site`, which `exe` shows, but private windows with their browser.
pub fn placed(site: &str, exe: &str) -> String {
    if site == PRIVATE_KEY && !exe.is_empty() { private_in(exe) } else { site.to_owned() }
}

/// What a browser itself is told for a name in those lists. Nothing if that is about another browser.
pub fn told_to(name: &str, exe: &str) -> Option<String> {
    match private_browser(name) {
        Some(browser) => browser.eq_ignore_ascii_case(exe).then(|| PRIVATE_KEY.to_owned()),
        None => Some(name.to_owned()),
    }
}

impl Shown {
    /// The name in the lists of websites, where a page of a browser and private windows have a place too. No website
    /// can be called like the last two.
    pub fn key(&self) -> String {
        match self {
            Shown::Site(name) => name.clone(),
            Shown::Page(word) => format!("{PAGE_KEY}{word}"),
            Shown::Private => PRIVATE_KEY.into(),
        }
    }

    /// Nothing if the text is no name in the form in which it is saved.
    pub fn from_key(key: &str) -> Option<Shown> {
        if key == PRIVATE_KEY || private_browser(key).is_some() {
            return Some(Shown::Private);
        }
        match key.strip_prefix(PAGE_KEY) {
            Some(word) => is_word(word).then(|| Shown::Page(word.into())),
            None => typed_address(key).filter(|a| a == key).map(Shown::Site),
        }
    }

    /// Without the part of the site.
    pub fn whole(&self) -> Shown {
        match self {
            Shown::Site(name) => Shown::Site(host(name).to_owned()),
            other => other.clone(),
        }
    }
}

/// Whether a name in those lists is no website.
pub fn is_inside(key: &str) -> bool {
    matches!(Shown::from_key(key), Some(Shown::Page(_) | Shown::Private))
}

/// What the user reads for a name in those lists.
pub fn called(key: &str) -> String {
    match Shown::from_key(key) {
        Some(Shown::Private) => match private_browser(key) {
            Some(exe) => format!("Private browsing in {}", title(exe)),
            None => "Private browsing".into(),
        },
        Some(Shown::Page(word)) => {
            let word = word.replace('-', " ");
            let (first, rest) = word.split_at(word.len().min(1));
            format!("{}{rest} page", first.to_uppercase())
        }
        _ => key.to_owned(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Page {
    /// None of the windows that the extension can see is in front.
    Elsewhere,
    /// Something that has no name here, such as a file that was opened in the browser.
    Nothing,
    Shown(Shown),
}

impl Page {
    pub fn shown(&self) -> Option<&Shown> {
        if let Page::Shown(s) = self { Some(s) } else { None }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// The extension wants to know what it may send.
    Ask,
    /// The page in front, and the number that the browser gives to its window.
    Page(Page, Option<u32>),
    /// This window no longer shows the site that was told for it. It need not be in front.
    Left(u32),
    /// Whether the user has allowed the extension in private windows.
    Access(bool),
    /// Whether a website that the user calls with can be heard, in whatever tab. Not which one.
    Call(bool),
}

/// What the extension needs to know to do its part. It compares addresses by itself.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wishes {
    /// Parts of sites that the user has named, such as `video.example/shorts`.
    pub parts: Vec<String>,
    /// What is under a pause screen, see `Shown::key`. Those tabs are muted.
    pub quiet: Vec<String>,
}

impl Wishes {
    /// Any program could send this, so everything that is no address is left out.
    pub fn parse(bytes: &[u8]) -> Option<Wishes> {
        let raw: Wishes = serde_json::from_slice(bytes).ok()?;
        let fine = |all: Vec<String>| all.into_iter().filter(|a| typed_address(a).as_ref() == Some(a)).collect();
        let quiet = raw.quiet.into_iter().filter(|q| Shown::from_key(q).is_some()).collect();
        Some(Wishes { parts: fine(raw.parts), quiet })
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
        if self.running && self.private {
            // An earlier CountLet would not understand the answer, so the extension waits for this.
            text["access"] = true.into();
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
    Page { page: String, window: Option<u32> },
    Access { private: bool },
    Call { on: bool },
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
            Raw::Page { page, window } => {
                Message::Page(Page::Shown(Shown::Page(Some(page).filter(|p| is_word(p))?)), window)
            }
            Raw::Call { on } => Message::Call(on),
            Raw::Access { private } => Message::Access(private),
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

const FIREFOX: &str = "firefox.exe";

/// Whether Windows itself can show that a window of this browser is private. Every other one needs the extension, but
/// Firefox forgets it each time it closes.
pub fn can_mark_private(exe: &str) -> bool {
    exe.eq_ignore_ascii_case(FIREFOX)
}

/// Whether a window with this group in the taskbar is private.
pub fn marks_private(exe: &str, group: &str) -> bool {
    can_mark_private(exe) && group.ends_with(";PrivateBrowsingAUMID")
}

/// How the user lets the extension see that a private window of this browser is in use.
pub fn private_steps(exe: &str) -> String {
    let (page, option) = match exe.to_lowercase().as_str() {
        FIREFOX => return "Open about:addons, select CountLet, then allow Run in Private Windows".into(),
        "msedge.exe" => ("edge", "Allow in InPrivate"),
        "brave.exe" => ("brave", "Allow in Private"),
        "opera.exe" => ("opera", "Allow in private mode"),
        "vivaldi.exe" => ("vivaldi", "Allow in Private"),
        _ => ("chrome", "Allow in Incognito"),
    };
    format!("Open {page}://extensions, select Details under CountLet, then turn on {option}")
}

/// The site of an address that may hold more than that.
pub fn host(address: &str) -> &str {
    address.split('/').next().unwrap_or(address)
}

/// Whether `name` is `address` itself or lies below it: `mail.site.example` and `site.example/images` lie below
/// `site.example`, and `site.example/images/a` lies below `site.example/images`. The private windows of one browser lie
/// below those of all.
pub fn is_within(name: &str, address: &str) -> bool {
    if name.starts_with(PRIVATE) {
        return name == address || address == PRIVATE_KEY;
    }
    let ((site, path), (wide, start)) = (split(name), split(address));
    site.strip_suffix(wide).is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
        && path.strip_prefix(start).is_some_and(|rest| start.is_empty() || rest.is_empty() || rest.starts_with('/'))
}

/// Of several names that hold for the same thing, the larger one is meant more exactly.
pub fn exactness(name: &str) -> (bool, usize) {
    (name != PRIVATE_KEY, name.len())
}

fn split(address: &str) -> (&str, &str) {
    address.split_once('/').unwrap_or((address, ""))
}

/// Whether a browser started this program to talk to its extension.
pub fn is_call(args: &[String]) -> bool {
    is_call_of(args, CHROMIUM_IDS)
}

fn is_call_of(args: &[String], ids: &[&str]) -> bool {
    match args {
        [first, ..] if first.strip_prefix("chrome-extension://").is_some_and(|id| ids.contains(&id.trim_end_matches('/'))) => true,
        [_, id, ..] => id == FIREFOX_ID,
        _ => false,
    }
}

/// The file that tells browsers where CountLet is and which extension may start it.
pub fn manifest(exe: &str, firefox: bool) -> String {
    let (key, ids) = if firefox {
        ("allowed_extensions", vec![FIREFOX_ID.to_owned()])
    } else {
        ("allowed_origins", CHROMIUM_IDS.iter().map(|id| format!("chrome-extension://{id}/")).collect())
    };
    serde_json::json!({ "name": HOST, "description": "CountLet usage tracking", "path": exe, "type": "stdio", key: ids })
        .to_string()
}

/// The browsers that CountLet can work with, and their names.
const KNOWN: [(&str, &str); 7] = [
    ("chrome.exe", "Google Chrome"),
    ("msedge.exe", "Microsoft Edge"),
    ("brave.exe", "Brave"),
    ("vivaldi.exe", "Vivaldi"),
    ("opera.exe", "Opera"),
    ("chromium.exe", "Chromium"),
    ("firefox.exe", "Firefox"),
];

/// Whether its private windows can have a limit.
pub fn is_known(exe: &str) -> bool {
    KNOWN.iter().any(|(e, _)| e.eq_ignore_ascii_case(exe))
}

/// Browsers go by their file names here.
pub fn title(exe: &str) -> String {
    let name = KNOWN.iter().find(|(e, _)| e.eq_ignore_ascii_case(exe)).map(|(_, name)| *name);
    name.unwrap_or(exe.trim_end_matches(".exe")).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_windows_of_one_browser_have_a_name_too() {
        let edge = private_in("MsEdge.exe");
        assert_eq!((edge.as_str(), called(&edge).as_str()), ("private:msedge.exe", "Private browsing in Microsoft Edge"));
        assert_eq!((Shown::from_key(&edge), placed(PRIVATE_KEY, "msedge.exe")), (Some(Shown::Private), edge.clone()));
        assert_eq!([placed("a.org", "msedge.exe"), placed(PRIVATE_KEY, "")], ["a.org", PRIVATE_KEY]);
        assert!(is_within(&edge, PRIVATE_KEY) && is_within(&edge, &edge));
        assert!(!is_within(PRIVATE_KEY, &edge) && !is_within(&edge, "private:chrome.exe") && !is_within(&edge, "exe"));
        assert_eq!([told_to(&edge, "msedge.exe").as_deref(), told_to(&edge, "chrome.exe").as_deref()], [Some(PRIVATE_KEY), None]);
        assert_eq!(told_to("a.org", "chrome.exe").as_deref(), Some("a.org"));
        for odd in ["private:.exe", "private:a", "private:a/b.exe"] {
            assert_eq!(Shown::from_key(odd), None, "{odd}");
        }
    }

    #[test]
    fn everything_in_a_browser_has_one_name() {
        for (shown, key, title) in [
            (Shown::Site("video.example/shorts".into()), "video.example/shorts", "video.example/shorts"),
            (Shown::Page("password-manager".into()), "page:password-manager", "Password manager page"),
            (Shown::Private, "private:windows", "Private browsing"),
        ] {
            assert_eq!((shown.key().as_str(), called(key).as_str()), (key, title));
            assert_eq!(Shown::from_key(key), Some(shown));
        }
        for odd in ["", "page:", "page:Wallet", "page:a/b", "private:", "A.org", "a.org/", "https://a.org", "a b"] {
            assert_eq!(Shown::from_key(odd), None, "{odd}");
        }
        assert!(is_inside("page:wallet") && is_inside(PRIVATE_KEY) && !is_inside("a.org") && !is_inside("page:"));
        assert!(!is_within("a.org", PRIVATE_KEY) && is_within(PRIVATE_KEY, PRIVATE_KEY));
        assert_eq!([site("page:wallet"), site(PRIVATE_KEY)], [None, None], "no website can say that it is one");
    }

    #[test]
    fn each_browser_has_its_own_way_to_allow_private_windows() {
        assert!(private_steps("MSEdge.exe").contains("edge://extensions") && private_steps("firefox.exe").contains("about:addons"));
        assert!(private_steps("chrome.exe").ends_with("Allow in Incognito") && private_steps("new.exe").contains("chrome://"));
    }

    #[test]
    fn browsers_have_their_full_names() {
        assert_eq!(title("MSEdge.exe"), "Microsoft Edge");
        assert_eq!(title("unknown.exe"), "unknown");
    }

    #[test]
    fn windows_shows_private_windows_of_firefox_by_itself() {
        for (exe, group, private) in [
            ("Firefox.exe", "308046B0AF4A39CB;PrivateBrowsingAUMID", true),
            ("firefox.exe", "308046B0AF4A39CB", false),
            ("chrome.exe", "Chrome;PrivateBrowsingAUMID", false),
        ] {
            assert_eq!(marks_private(exe, group), private, "{exe} {group}");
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
        assert_eq!(text["access"], serde_json::Value::Null);
        let private = State { sites: false, private: true, ..on }.text(&w);
        assert!(!private.contains("a.org") && private.contains(r#""access":true"#));
        let there = Wishes::parse(&serde_json::to_vec(&w).unwrap());
        assert_eq!(there, Some(w));
        let odd = Wishes::parse(br#"{"parts":["a.org/b","https://a.org/c","x","a.org/D"],"quiet":["","page:wallet","page:A","private:windows"]}"#).unwrap();
        assert_eq!(odd, Wishes { parts: vec!["a.org/b".into()], quiet: vec!["page:wallet".into(), "private:windows".into()] });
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
        let page = |word: &str, window| Some(Message::Page(Page::Shown(Shown::Page(word.into())), window));
        assert_eq!(parse(r#"{"is":"page","page":"new-tab-page","window":7}"#), page("new-tab-page", Some(7)));
        assert_eq!(parse(r#"{"is":"access","private":true}"#), Some(Message::Access(true)));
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
            r#"{"is":"page","page":"chrome://settings/passwords"}"#,
            r#"{"is":"page","page":""}"#,
            r#"{"is":"answer","page":"wallet"}"#,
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
    fn every_store_version_is_let_in_and_another_extension_is_not() {
        let ids = ["aaaa", "bbbb"];
        for (address, yes) in [("chrome-extension://aaaa/", true), ("chrome-extension://bbbb", true), ("chrome-extension://cccc/", false), ("aaaa", false)] {
            assert_eq!(is_call_of(&[address.to_owned()], &ids), yes, "{address}");
        }
        let m: serde_json::Value = serde_json::from_str(&manifest("x", false)).unwrap();
        assert_eq!(m["allowed_origins"].as_array().unwrap().len(), CHROMIUM_IDS.len());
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
