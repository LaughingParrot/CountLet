//! The link to the browser extension. The browser starts CountLet once more as a small relay, which has
//! no window to see and opens no network connection. It passes on the site, and gives the extension the usage for a
//! chat when the user asks for it there.

use super::program;
use countlet_core::{
    chat,
    browser::{manifest, Message, Page, State, Wishes, HOST, LONGEST_MESSAGE},
    replace_file,
};
use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::mpsc::channel,
};
use windows::{
    core::{w, Result, HSTRING, PCWSTR},
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, HWND, LPARAM, LRESULT, WPARAM},
        Globalization::IdnToAscii,
        System::{DataExchange::COPYDATASTRUCT, LibraryLoader::GetModuleHandleW, Registry::*},
        UI::WindowsAndMessaging::*,
    },
};

/// The window of the usage thread.
pub const TRACKER: PCWSTR = if cfg!(test) { w!("CountLetUsageTest") } else { w!("CountLetUsage") };
// Tests never meet the CountLet that the user has open, nor its browsers.
pub const CLASS: PCWSTR = if cfg!(test) { w!("CountLetLinkTest") } else { w!("CountLetLink") };

/// A page from a browser: the browser's file name, a line break, and what the extension sent.
const PAGE: usize = 0x436F_756E;
/// The browser has ended.
const GONE: usize = PAGE + 1;
/// To a relay: what the extension has to know, as JSON.
const WISHES: usize = PAGE + 2;
/// More than all addresses that can be named.
const LONGEST_WISHES: usize = 1 << 18;
const LOOK_AGAIN: u32 = WM_APP + 1;
const FROM_BROWSER: u32 = WM_APP + 2;
const ASK: u32 = WM_APP + 3;
const WISHED: u32 = WM_APP + 4;
const CHECK: u32 = WM_APP + 5;
/// Asks the extension what is in front now. It does not hear of every change from the browser.
const QUESTION: &str = r#"{"look":true}"#;
/// Asks the extension whether it may see private windows.
const CHECK_QUESTION: &str = r#"{"check":true}"#;
const ANSWER_MS: u32 = 2000;
/// A relay has nothing else to do.
const RELAY_MS: u32 = 300;
const RETRY: usize = 1;
const RETRY_MS: u32 = 3000;
/// Looks whether CountLet is still there, as long as tabs are muted for it.
const ALIVE: usize = 2;
const ALIVE_MS: u32 = 3000;
const NOTHING: &[u8] = br#"{"is":"nothing"}"#;

/// What arrived from a relay.
#[derive(Debug, PartialEq, Eq)]
pub struct News {
    pub relay: isize,
    /// Nothing once the browser has ended.
    pub said: Option<(String, Message)>,
}

/// What a message with a copy brought, unless it is too long.
fn copied<'a>(l: LPARAM, longest: usize) -> Option<(usize, &'a [u8])> {
    // Windows made this copy and keeps it until the message is answered.
    let data = unsafe { (l.0 as *const COPYDATASTRUCT).as_ref() }?;
    let size = data.cbData as usize;
    if size == 0 || data.lpData.is_null() {
        return Some((data.dwData, &[]));
    }
    (size <= longest).then(|| (data.dwData, unsafe { std::slice::from_raw_parts(data.lpData as *const u8, size) }))
}

fn read_wishes(l: LPARAM) -> Option<Wishes> {
    copied(l, LONGEST_WISHES).filter(|(kind, _)| *kind == WISHES).and_then(|(_, bytes)| Wishes::parse(bytes))
}

/// Reads what another process sent with `WM_COPYDATA`. Any program could send it, so nothing is trusted.
pub fn read(w: WPARAM, l: LPARAM) -> Option<News> {
    let relay = w.0 as isize;
    let (kind, bytes) = copied(l, LONGEST_MESSAGE + 300)?;
    if kind == GONE {
        return Some(News { relay, said: None });
    }
    if kind != PAGE {
        return None;
    }
    let end = bytes.iter().position(|b| *b == b'\n')?;
    let exe = std::str::from_utf8(&bytes[..end]).ok()?.to_lowercase();
    Some(News { relay, said: Some((exe, Message::parse(&bytes[end + 1..])?)) })
}

/// Tells all relays that CountLet's settings have changed.
pub fn tell_relays() {
    let mut last = None;
    while let Ok(relay) = unsafe { FindWindowExW(None, last, CLASS, None) } {
        let _ = unsafe { PostMessageW(Some(relay), LOOK_AGAIN, WPARAM(0), LPARAM(0)) };
        last = Some(relay);
    }
}

/// Asks one browser what is in front now.
pub fn ask(relay: isize) {
    post(relay, ASK);
}

/// Asks one browser whether the extension may see private windows.
pub fn check(relay: isize) {
    post(relay, CHECK);
}

fn post(relay: isize, message: u32) {
    let _ = unsafe { PostMessageW(Some(HWND(relay as *mut c_void)), message, WPARAM(0), LPARAM(0)) };
}

/// Tells one browser what it has to know. False if it did not hear it.
pub fn wish(relay: isize, wishes: &Wishes) -> bool {
    let text = serde_json::to_vec(wishes).unwrap_or_default();
    let copy = COPYDATASTRUCT { dwData: WISHES, cbData: text.len() as u32, lpData: text.as_ptr() as *mut c_void };
    let (relay, mut heard) = (HWND(relay as *mut c_void), 0usize);
    let copy = LPARAM(&raw const copy as isize);
    unsafe { SendMessageTimeoutW(relay, WM_COPYDATA, WPARAM(0), copy, SMTO_ABORTIFHUNG, RELAY_MS, Some(&mut heard)) };
    heard != 0
}

/// A site as browsers write it: `münchen.de` is `xn--mnchen-3ya.de`.
pub fn plain_name(site: &str) -> Option<String> {
    if site.is_ascii() {
        return Some(site.into());
    }
    let wide: Vec<u16> = site.encode_utf16().collect();
    let mut plain = [0u16; 256];
    let size = unsafe { IdnToAscii(0, &wide, Some(&mut plain)) };
    (size > 0).then(|| String::from_utf16_lossy(&plain[..size as usize]))
}

pub fn exists(relay: isize) -> bool {
    unsafe { IsWindow(Some(HWND(relay as *mut c_void))) }.as_bool()
}

// ---- The relay ----

struct Relay {
    window: HWND,
    browser: String,
    /// What the extension was last told.
    told: Option<State>,
    /// The page it last sent.
    page: Option<Vec<u8>>,
    /// CountLet was too busy to answer, and is asked again. Holds whether the extension waits for the answer.
    owed: Option<bool>,
    wishes: Wishes,
}

impl Relay {
    /// Nothing while CountLet is too busy to answer.
    fn send(&self, kind: usize, data: &[u8]) -> Option<State> {
        let tracker = unsafe { FindWindowW(TRACKER, None) };
        let Ok(tracker) = tracker else {
            let running = unsafe { FindWindowW(super::hub::CLASS, None) }.is_ok();
            return Some(State { running, ..Default::default() });
        };
        let copy = COPYDATASTRUCT { dwData: kind, cbData: data.len() as u32, lpData: data.as_ptr() as *mut c_void };
        let mut answer = 0usize;
        unsafe {
            SendMessageTimeoutW(
                tracker,
                WM_COPYDATA,
                WPARAM(self.window.0 as usize),
                LPARAM(&raw const copy as isize),
                SMTO_ABORTIFHUNG,
                ANSWER_MS,
                Some(&mut answer),
            );
        }
        State::from_number(answer as u32)
    }

    /// False when the browser does not listen any more.
    fn pass(&mut self, said: &[u8], is_question: bool) -> bool {
        let mut data = self.browser.clone().into_bytes();
        data.push(b'\n');
        data.extend_from_slice(said);
        let state = self.send(PAGE, &data);
        match self.news_from(state, is_question) {
            Some(news) => write(&mut io::stdout().lock(), &news.text(&self.wishes)).is_ok(),
            None => true,
        }
    }

    /// What the extension must hear after this answer.
    fn news_from(&mut self, state: Option<State>, is_question: bool) -> Option<State> {
        let is_question = is_question || self.owed == Some(true);
        let Some(state) = state else {
            // Not knowing is no reason to tell the extension that something was turned off.
            self.owed = Some(is_question);
            unsafe { SetTimer(Some(self.window), RETRY, RETRY_MS, None) };
            return None;
        };
        self.owed = None;
        if self.told == Some(state) {
            return is_question.then_some(state);
        }
        // The extension sends its page again when it hears this.
        self.page = None;
        self.told = Some(state);
        Some(state)
    }

    fn heard(&mut self, mut said: Vec<u8>) -> bool {
        let message = Message::parse(&said).unwrap_or_else(|| {
            // The site before must not go on counting.
            said = NOTHING.to_vec();
            Message::Page(Page::Nothing, None)
        });
        let is_question = message == Message::Ask;
        if matches!(message, Message::Page(..)) {
            self.page = Some(said.clone());
        }
        self.pass(&said, is_question)
    }

    fn look_again(&mut self) -> bool {
        let said = self.page.clone().unwrap_or_else(|| br#"{"is":"ask"}"#.to_vec());
        self.pass(&said, false)
    }

    /// What the extension must hear now that CountLet has these wishes. Nothing before it knows the state.
    fn wish_text(&mut self, w: Wishes) -> Option<String> {
        self.wishes = w;
        self.told.map(|s| s.text(&self.wishes))
    }

    fn wished(&mut self, w: Wishes) -> bool {
        if !w.quiet.is_empty() {
            unsafe { SetTimer(Some(self.window), ALIVE, ALIVE_MS, None) };
        }
        self.wish_text(w).is_none_or(|text| write(&mut io::stdout().lock(), &text).is_ok())
    }

    /// CountLet may have ended without a word. The extension gives the sound back when it hears that.
    fn is_alive(&mut self) -> bool {
        let gone = unsafe { FindWindowW(TRACKER, None) }.is_err();
        if gone {
            self.wishes = Wishes::default();
        }
        if self.wishes.quiet.is_empty() {
            let _ = unsafe { KillTimer(Some(self.window), ALIVE) };
        }
        !gone || self.look_again()
    }

    fn ask(&mut self) -> bool {
        (self.owed.is_none() || self.look_again()) && write(&mut io::stdout().lock(), QUESTION).is_ok()
    }
}

fn write(to: &mut impl Write, text: &str) -> io::Result<()> {
    to.write_all(&(text.len() as u32).to_ne_bytes())?;
    to.write_all(text.as_bytes())?;
    to.flush()
}

/// One message of the browser, or nothing at the end or after something unusable.
fn next(from: &mut impl Read) -> Option<Vec<u8>> {
    let mut size = [0; 4];
    from.read_exact(&mut size).ok()?;
    let size = u32::from_ne_bytes(size) as usize;
    if size > LONGEST_MESSAGE {
        return None;
    }
    let mut said = vec![0; size];
    from.read_exact(&mut said).ok()?;
    Some(said)
}

/// The browser that started this relay. Some start it through a command window.
fn browser() -> String {
    let all = program::all();
    let mut pid = std::process::id();
    for _ in 0..4 {
        let Some(p) = all.get(&pid).and_then(|me| all.get(&me.parent).map(|p| (me.parent, p))) else { break };
        if !p.1.exe.eq_ignore_ascii_case("cmd.exe") {
            return p.1.exe.clone();
        }
        pid = p.0;
    }
    String::new()
}

thread_local! {
    static STOP: Cell<bool> = const { Cell::new(false) };
    /// What CountLet has sent. The message that brings it may arrive in the middle of other work.
    static NEW_WISHES: RefCell<Option<Wishes>> = const { RefCell::new(None) };
}

unsafe extern "system" fn on_message(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if matches!(message, WM_CLOSE | WM_ENDSESSION) {
        STOP.set(true);
        let _ = unsafe { PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0)) };
        return LRESULT(0);
    }
    if message == WM_COPYDATA {
        let Some(wishes) = read_wishes(l) else { return LRESULT(0) };
        NEW_WISHES.set(Some(wishes));
        let _ = unsafe { PostMessageW(Some(window), WISHED, WPARAM(0), LPARAM(0)) };
        return LRESULT(1);
    }
    unsafe { DefWindowProcW(window, message, w, l) }
}

/// Runs until the browser closes the link. `usage` answers the extension when the user wants to add it to a chat.
pub fn relay(usage: impl Fn(&chat::Ask) -> String) -> Result<()> {
    let window = unsafe {
        let instance = GetModuleHandleW(None)?.into();
        let class =
            WNDCLASSW { lpfnWndProc: Some(on_message), hInstance: instance, lpszClassName: CLASS, ..Default::default() };
        RegisterClassW(&class);
        CreateWindowExW(WS_EX_TOOLWINDOW, CLASS, CLASS, WS_POPUP, 0, 0, 0, 0, None, None, Some(instance), None)?
    };
    let to = window.0 as isize;
    let (tell, news) = channel();
    std::thread::spawn(move || {
        let mut from = io::stdin().lock();
        loop {
            let said = next(&mut from);
            let ends = said.is_none();
            let window = HWND(to as *mut c_void);
            // The message only wakes the other thread. Any program could send one.
            let woken = tell.send(said).is_ok()
                && unsafe { PostMessageW(Some(window), FROM_BROWSER, WPARAM(0), LPARAM(0)) }.is_ok();
            if ends || !woken {
                return;
            }
        }
    });
    let mut r = Relay { window, browser: browser(), told: None, page: None, owed: None, wishes: Wishes::default() };
    let mut m = MSG::default();
    while unsafe { GetMessageW(&mut m, None, 0, 0) }.0 > 0 && !STOP.get() {
        let goes_on = match m.message {
            FROM_BROWSER => news.try_iter().all(|said: Option<Vec<u8>>| {
                said.is_some_and(|s| match chat::Ask::parse(&s) {
                    Some(ask) => write(&mut io::stdout().lock(), &usage(&ask)).is_ok(),
                    None => r.heard(s),
                })
            }),
            LOOK_AGAIN => r.look_again(),
            WM_TIMER if m.wParam.0 == ALIVE => r.is_alive(),
            WM_TIMER => {
                let _ = unsafe { KillTimer(Some(window), RETRY) };
                r.owed.is_none() || r.look_again()
            }
            ASK => r.ask(),
            CHECK => write(&mut io::stdout().lock(), CHECK_QUESTION).is_ok(),
            WISHED => NEW_WISHES.take().is_none_or(|w| r.wished(w)),
            _ => {
                unsafe { DispatchMessageW(&m) };
                true
            }
        };
        if !goes_on {
            break;
        }
    }
    r.send(GONE, &[]);
    Ok(())
}

// ---- Making CountLet known to browsers ----

/// Where each browser keeps its own settings, and whether it is of the Firefox kind.
const BROWSERS: [(&str, bool); 6] = [
    ("Google\\Chrome", false),
    ("Microsoft\\Edge", false),
    ("BraveSoftware\\Brave-Browser", false),
    ("Vivaldi", false),
    ("Chromium", false),
    ("Mozilla", true),
];

fn has_key(path: &str) -> bool {
    let mut key = HKEY::default();
    let found = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(path), None, KEY_READ, &mut key) };
    if found.is_ok() {
        let _ = unsafe { RegCloseKey(key) };
    }
    found.is_ok()
}

/// The text of a key itself.
fn value_of(key: &HSTRING) -> Option<String> {
    let mut text = [0u16; 1024];
    let mut size = size_of_val(&text) as u32;
    let out = Some(text.as_mut_ptr().cast());
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key, None, RRF_RT_REG_SZ, None, out, Some(&mut size)) }.ok().ok()?;
    let end = text.iter().position(|c| *c == 0)?;
    String::from_utf16(&text[..end]).ok()
}

/// Lets the extension in all browsers of this user reach CountLet, or takes that back.
pub fn register(folder: &Path, on: bool) -> io::Result<()> {
    register_in("Software", folder, on)
}

fn register_in(root: &str, folder: &Path, on: bool) -> io::Result<()> {
    let files = [folder.join("chromium.json"), folder.join("firefox.json")];
    if on {
        let exe = std::env::current_exe()?;
        fs::create_dir_all(folder)?;
        for (file, firefox) in files.iter().zip([false, true]) {
            let text = manifest(&exe.to_string_lossy(), firefox);
            if fs::read_to_string(file).ok().as_ref() != Some(&text) {
                replace_file(file, text.as_bytes())?;
            }
        }
    }
    for (browser, firefox) in BROWSERS {
        let key = HSTRING::from(format!("{root}\\{browser}\\NativeMessagingHosts\\{HOST}"));
        let file = HSTRING::from(files[usize::from(firefox)].as_path());
        if !on {
            // Another copy of CountLet may have its own.
            if value_of(&key).is_some_and(|old| !old.eq_ignore_ascii_case(&file.to_string_lossy())) {
                continue;
            }
            match unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &key) } {
                ERROR_FILE_NOT_FOUND => {}
                code => code.ok().map_err(io::Error::from)?,
            }
        } else if has_key(&format!("{root}\\{browser}")) {
            let size = (file.len() as u32 + 1) * 2;
            let value = Some(file.as_ptr().cast());
            unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &key, None, REG_SZ.0, value, size) }
                .ok()
                .map_err(io::Error::from)?;
        }
    }
    if !on {
        for f in files {
            let _ = fs::remove_file(f);
        }
    }
    Ok(())
}

const SCRIPT: &str = include_str!("../../../../extension/background.js");
const PAGES_SCRIPT: &str = include_str!("../../../../extension/pages.js");
const QUESTION_SCRIPT: &str = include_str!("../../../../extension/question.js");
const POPUP: &str = include_str!("../../../../extension/popup.html");
const POPUP_SCRIPT: &str = include_str!("../../../../extension/popup.js");
const CHAT_SCRIPT: &str = include_str!("../../../../extension/chat.js");
const INSERT_SCRIPT: &str = include_str!("../../../../extension/insert.js");
const ICONS: [(&str, &[u8]); 3] = [
    ("icon-16.png", include_bytes!("../../../../extension/icon-16.png")),
    ("icon-48.png", include_bytes!("../../../../extension/icon-48.png")),
    ("icon-128.png", include_bytes!("../../../../extension/icon-128.png")),
];

fn extension_in(folder: &Path, firefox: bool) -> PathBuf {
    folder.join(if firefox { "Firefox extension" } else { "Extension" })
}

/// Brings the copies of the extension up to date that browsers were given. They read them again when they start.
pub fn refresh_extension(folder: &Path) -> io::Result<()> {
    for firefox in [false, true] {
        if extension_in(folder, firefox).is_dir() {
            write_extension(folder, firefox)?;
        }
    }
    Ok(())
}

/// Writes the extension as a folder that a browser can load. Gives that folder.
pub fn write_extension(folder: &Path, firefox: bool) -> io::Result<PathBuf> {
    let to = extension_in(folder, firefox);
    fs::create_dir_all(&to)?;
    let manifest = if firefox {
        include_str!("../../../../extension/manifest.firefox.json")
    } else {
        include_str!("../../../../extension/manifest.json")
    };
    let texts = [
        ("background.js", SCRIPT),
        ("pages.js", PAGES_SCRIPT),
        ("question.js", QUESTION_SCRIPT),
        ("popup.html", POPUP),
        ("popup.js", POPUP_SCRIPT),
        ("chat.js", CHAT_SCRIPT),
        ("insert.js", INSERT_SCRIPT),
        ("manifest.json", manifest),
    ];
    for (name, bytes) in texts.map(|(n, t)| (n, t.as_bytes())).into_iter().chain(ICONS) {
        let file = to.join(name);
        if fs::read(&file).ok().as_deref() != Some(bytes) {
            replace_file(&file, bytes)?;
        }
    }
    Ok(to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use countlet_core::browser::{Shown, CHROMIUM_ID, FIREFOX_ID};

    #[test]
    fn the_extension_hears_the_wishes_once_it_knows_the_state() {
        let window = HWND::default();
        let mut r = Relay { window, browser: String::new(), told: None, page: None, owed: None, wishes: Wishes::default() };
        let w = Wishes { parts: vec!["b.org/x".into()], quiet: vec!["a.org".into()], ..Default::default() };
        assert_eq!(r.wish_text(w.clone()), None);
        r.told = Some(State { running: true, sites: true, private: false });
        let text: serde_json::Value = serde_json::from_str(&r.wish_text(w).unwrap()).unwrap();
        let want = serde_json::json!({ "running": true, "sites": true, "private": false, "parts": ["b.org/x"], "quiet": ["a.org"], "asks": [], "later": [], "pages": [] });
        assert_eq!(text, want);
        r.told = Some(State::default());
        assert!(!r.wish_text(r.wishes.clone()).unwrap().contains("org"), "website tracking is off");
    }

    #[test]
    fn messages_of_the_browser() {
        let mut bytes = Vec::new();
        write(&mut bytes, r#"{"is":"ask"}"#).unwrap();
        write(&mut bytes, "").unwrap();
        bytes.extend([9, 0, 0]);
        let mut from = bytes.as_slice();
        assert_eq!(next(&mut from).as_deref(), Some(&br#"{"is":"ask"}"#[..]));
        assert_eq!(next(&mut from).as_deref(), Some(&b""[..]));
        assert_eq!(next(&mut from), None, "the link was cut");
        let long = (LONGEST_MESSAGE as u32 + 1).to_ne_bytes();
        assert_eq!(next(&mut long.as_slice()), None);
        assert_eq!(next(&mut u32::MAX.to_ne_bytes().as_slice()), None);
    }

    #[test]
    fn a_busy_countlet_has_not_turned_anything_off() {
        let on = State { running: true, sites: true, private: true };
        let off = State { running: true, ..Default::default() };
        let page = Some(br#"{"is":"private"}"#.to_vec());
        let window = HWND::default();
        let mut r = Relay { window, browser: String::new(), told: Some(on), page: page.clone(), owed: None, wishes: Wishes::default() };
        assert_eq!(r.news_from(None, false), None);
        assert_eq!((r.told, &r.page, r.owed), (Some(on), &page, Some(false)));
        assert_eq!(r.news_from(Some(on), false), None);
        assert_eq!((&r.page, r.owed), (&page, None));
        // The extension still gets an answer to its question later.
        assert_eq!(r.news_from(None, true), None);
        assert_eq!(r.news_from(None, false), None);
        assert_eq!(r.news_from(Some(on), false), Some(on));
        assert_eq!(r.news_from(Some(off), false), Some(off), "really turned off");
        assert_eq!((r.told, r.page), (Some(off), None));
    }

    #[test]
    fn names_in_other_letters() {
        assert_eq!(plain_name("münchen.de").as_deref(), Some("xn--mnchen-3ya.de"));
        assert_eq!(plain_name("a.org").as_deref(), Some("a.org"));
        assert_eq!(plain_name("[::1]").as_deref(), Some("[::1]"));
        assert_eq!(plain_name(&"ü".repeat(300)), None);
    }

    #[test]
    fn nothing_from_other_programs_is_trusted() {
        let given = |kind, bytes: &[u8]| {
            let data = COPYDATASTRUCT { dwData: kind, cbData: bytes.len() as u32, lpData: bytes.as_ptr() as *mut c_void };
            read(WPARAM(7), LPARAM(&raw const data as isize))
        };
        let page = Message::Page(Page::Shown(Shown::Site("a.org".into())), None);
        let said = Some(("chrome.exe".to_owned(), page));
        assert_eq!(given(PAGE, b"Chrome.exe\n{\"is\":\"site\",\"site\":\"a.org\"}"), Some(News { relay: 7, said }));
        assert_eq!(given(GONE, b""), Some(News { relay: 7, said: None }));
        for bad in [&b"chrome.exe"[..], b"\xFF\n{\"is\":\"ask\"}", b"chrome.exe\n", &[b'a'; 9000], b""] {
            assert_eq!(given(PAGE, bad), None);
        }
        assert_eq!(given(1, b"chrome.exe\n{\"is\":\"ask\"}"), None);
        let wished = |kind, bytes: &[u8]| {
            let data = COPYDATASTRUCT { dwData: kind, cbData: bytes.len() as u32, lpData: bytes.as_ptr() as *mut c_void };
            read_wishes(LPARAM(&raw const data as isize))
        };
        let text = br#"{"parts":["a.org/b"],"quiet":[]}"#;
        assert_eq!(wished(WISHES, text).map(|w| w.parts), Some(vec!["a.org/b".to_owned()]));
        assert_eq!([wished(PAGE, text), wished(WISHES, b""), wished(WISHES, &vec![b' '; LONGEST_WISHES + 1])], [None, None, None]);
        assert_eq!(read_wishes(LPARAM(0)), None);
        assert_eq!(read(WPARAM(0), LPARAM(0)), None);
    }

    #[test]
    fn browsers_find_countlet_only_while_it_is_wanted() {
        let root = format!("Software\\CountLet-link-test-{}", std::process::id());
        let dir = std::env::temp_dir().join(format!("countlet-link-{}", std::process::id()));
        let make = HSTRING::from(format!("{root}\\Google\\Chrome"));
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &make, w!("x"), REG_SZ.0, Some([0u16; 1].as_ptr().cast()), 2) }.ok().unwrap();
        let key = format!("{root}\\Google\\Chrome\\NativeMessagingHosts\\{HOST}");
        register_in(&root, &dir, true).unwrap();
        register_in(&root, &dir, true).unwrap();
        let on = (has_key(&key), has_key(&format!("{root}\\Vivaldi")), dir.join("chromium.json").exists());
        register_in(&root, &dir.join("another"), false).unwrap();
        let kept = has_key(&key);
        register_in(&root, &dir, false).unwrap();
        register_in(&root, &dir, false).unwrap();
        let off = (has_key(&key), has_key(&format!("{root}\\Google\\Chrome")), dir.join("chromium.json").exists());
        let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(root)) };
        let _ = fs::remove_dir_all(dir);
        assert_eq!(on, (true, false, true), "only browsers that are there");
        assert!(kept, "another copy's entry");
        assert_eq!(off, (false, true, false));
    }

    #[test]
    fn the_extension_is_complete() {
        let dir = std::env::temp_dir().join(format!("countlet-extension-{}", std::process::id()));
        refresh_extension(&dir).unwrap();
        assert!(!dir.exists(), "nobody has asked for one yet");
        for firefox in [false, true] {
            let to = write_extension(&dir, firefox).unwrap();
            fs::write(to.join("popup.js"), "of an older version").unwrap();
            refresh_extension(&dir).unwrap();
            assert_eq!(fs::read_to_string(to.join("popup.js")).unwrap(), POPUP_SCRIPT);
            let text = fs::read_to_string(to.join("manifest.json")).unwrap();
            for part in text.split('"').filter(|p| [".js", ".html", ".png"].iter().any(|e| p.ends_with(e))) {
                assert!(to.join(part).exists(), "{part}");
            }
            for name in ["pages.js", "question.js", "chat.js", "insert.js"] {
                assert!(to.join(name).exists(), "{name}");
            }
            assert!(!text.contains("http"), "it may not reach any site");
            assert_eq!(text.contains(FIREFOX_ID), firefox);
            assert_eq!(text.contains("\"key\""), !firefox, "the key gives the name {CHROMIUM_ID}");
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
