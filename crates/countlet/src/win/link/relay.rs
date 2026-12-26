//! The relay: CountLet without a window to see, started by a browser for as long as that runs.

use super::{program, read_wishes, ASK, CHECK, CLASS, GONE, LOOK_AGAIN, PAGE, TRACKER, WISHED};
use countlet_core::{browser::{Message, Page, State, Wishes, LONGEST_MESSAGE}, chat};
use std::{cell::{Cell, RefCell}, ffi::c_void, io::{self, Read, Write}, sync::mpsc::channel};
use windows::{
    core::Result,
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::{DataExchange::COPYDATASTRUCT, LibraryLoader::GetModuleHandleW},
        UI::WindowsAndMessaging::*,
    },
};

const FROM_BROWSER: u32 = WM_APP + 2;
/// Asks the extension what is in front now. It does not hear of every change from the browser.
const QUESTION: &str = r#"{"look":true}"#;
/// Asks the extension whether it may see private windows.
const CHECK_QUESTION: &str = r#"{"check":true}"#;
const ANSWER_MS: u32 = 2000;
const RETRY: usize = 1;
const RETRY_MS: u32 = 3000;
/// Looks whether CountLet is still there, as long as tabs are muted for it.
const ALIVE: usize = 2;
const ALIVE_MS: u32 = 3000;
const NOTHING: &[u8] = br#"{"is":"nothing"}"#;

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
            let running = unsafe { FindWindowW(crate::win::hub::CLASS, None) }.is_ok();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_extension_hears_the_wishes_once_it_knows_the_state() {
        let window = HWND::default();
        let mut r = Relay { window, browser: String::new(), told: None, page: None, owed: None, wishes: Wishes::default() };
        let w = Wishes { parts: vec!["b.org/x".into()], quiet: vec!["a.org".into()], ..Default::default() };
        assert_eq!(r.wish_text(w.clone()), None);
        r.told = Some(State { running: true, sites: true, private: false });
        let text: serde_json::Value = serde_json::from_str(&r.wish_text(w).unwrap()).unwrap();
        let want = serde_json::json!({ "running": true, "sites": true, "private": false, "parts": ["b.org/x"], "quiet": ["a.org"], "asks": [], "later": [], "pages": [], "calls": [] });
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
}
