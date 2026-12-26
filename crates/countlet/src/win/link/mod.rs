//! The link to the browser extension. The browser starts CountLet once more as a small relay, which has
//! no window to see and opens no network connection. It passes on the site, and gives the extension the usage for a
//! chat when the user asks for it there.

use super::program;
use countlet_core::{browser::{Message, Wishes, LONGEST_MESSAGE}, extension::{Reply, Status}};
use std::ffi::c_void;
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        Globalization::IdnToAscii,
        System::DataExchange::COPYDATASTRUCT,
        UI::WindowsAndMessaging::*,
    },
};

use talk::{REPLY, STATUS};

mod install;
mod relay;
mod talk;

pub use install::{refresh_extension, register, write_extension};
pub use relay::relay;
pub use talk::{give_status, heard, reply, tell_status, Word};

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
const ASK: u32 = WM_APP + 3;
const WISHED: u32 = WM_APP + 4;
const CHECK: u32 = WM_APP + 5;
/// A relay has nothing else to do.
const RELAY_MS: u32 = 300;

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

/// What CountLet has sent to a relay.
#[derive(Debug, PartialEq, Eq)]
enum FromCountLet {
    Wishes(Wishes),
    Status(Status),
    Reply(Reply),
}

fn read_answer(l: LPARAM) -> Option<FromCountLet> {
    let (kind, bytes) = copied(l, LONGEST_WISHES)?;
    match kind {
        WISHES => Wishes::parse(bytes).map(FromCountLet::Wishes),
        STATUS => serde_json::from_slice(bytes).ok().map(FromCountLet::Status),
        REPLY => serde_json::from_slice(bytes).ok().map(FromCountLet::Reply),
        _ => None,
    }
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
    send(relay, WISHES, &serde_json::to_vec(wishes).unwrap_or_default())
}

fn send(relay: isize, kind: usize, text: &[u8]) -> bool {
    let copy = COPYDATASTRUCT { dwData: kind, cbData: text.len() as u32, lpData: text.as_ptr() as *mut c_void };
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

#[cfg(test)]
mod tests {
    use super::*;
    use countlet_core::browser::{Page, Shown};

    #[test]
    fn names_in_other_letters() {
        assert_eq!(plain_name("münchen.de").as_deref(), Some("xn--mnchen-3ya.de"));
        assert_eq!(plain_name("a.org").as_deref(), Some("a.org"));
        assert_eq!(plain_name("[::1]").as_deref(), Some("[::1]"));
        assert_eq!(plain_name(&"ü".repeat(300)), None);
    }

    fn text_of_nothing() -> &'static [u8] {
        br#"{"id":1,"do":{"want":"everything"}}"#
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
        let to_main = |kind, bytes: &[u8]| {
            let data = COPYDATASTRUCT { dwData: kind, cbData: bytes.len() as u32, lpData: bytes.as_ptr() as *mut c_void };
            heard(WPARAM(7), LPARAM(&raw const data as isize)).map(|(_, w)| w)
        };
        assert_eq!(to_main(PAGE, br#"{"is":"call","on":true}"#), Some(Word::Call(true)));
        assert_eq!(to_main(PAGE, br#"{"is":"site","site":"a.org"}"#), None, "that is for the usage thread");
        assert_eq!([to_main(talk::HELLO, b""), to_main(GONE, b"")], [Some(Word::Hello), Some(Word::Gone)]);
        assert!(to_main(talk::ASKED, br#"{"id":1,"do":{"want":"day"}}"#).is_some() && to_main(talk::ASKED, text_of_nothing()).is_none());
        let wished = |kind, bytes: &[u8]| {
            let data = COPYDATASTRUCT { dwData: kind, cbData: bytes.len() as u32, lpData: bytes.as_ptr() as *mut c_void };
            read_answer(LPARAM(&raw const data as isize))
        };
        let text = br#"{"parts":["a.org/b"],"quiet":[]}"#;
        let parts = vec!["a.org/b".to_owned()];
        assert_eq!(wished(WISHES, text), Some(FromCountLet::Wishes(Wishes { parts, ..Default::default() })));
        let status = serde_json::to_vec(&Status::default()).unwrap();
        assert_eq!(wished(STATUS, &status), Some(FromCountLet::Status(Status::default())));
        assert_eq!([wished(STATUS, text), wished(REPLY, text)], [None, None]);
        assert_eq!([wished(PAGE, text), wished(WISHES, b""), wished(WISHES, &vec![b' '; LONGEST_WISHES + 1])], [None, None, None]);
        assert_eq!(read_answer(LPARAM(0)), None);
        assert_eq!(heard(WPARAM(0), LPARAM(0)), None);
        assert_eq!(read(WPARAM(0), LPARAM(0)), None);
    }
}
