//! The usage thread. It listens to Windows through a hidden window and writes about once a minute.

use super::{
    nights::last_nights,
    browsers::{Browsers, Now as Showing, SETTLE_MS},
    figures::{Figures, Reach},
    raw::{Part, Table},
    store::{delete_all, Details, Fault, KnownApp, Rows, Store},
    watcher::{App, Now, Presence, Watcher},
    AppRow, Ask, Order, Report,
};
use crate::diag;
use crate::win::{
    audible::is_audible,
    clock,
    group,
    hush::{self, Hush, Scene},
    link,
    program::{behind, each_window, in_front, Program, Seen},
    quiet,
    window,
};
use countlet_core::{
    browser::{host, is_within, Message, Page, Shown, State, Wishes},
    alerts::Alert,
    care::{cover_of, Care, Cover, Moment, REST},
    focus::{Focus, FocusList, FocusNotice},
    health::Problem,
    log::Deed,
    report,
    rules::Kind,
    settings::{HealthSettings, Keep, UsageSettings},
    usage::{Ended, Stamp},
};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet, HashMap, VecDeque},
    ffi::c_void,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicIsize, Ordering},
        mpsc::Receiver,
    },
};
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM, LRESULT, WPARAM},
        System::{
            Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED},
            LibraryLoader::GetModuleHandleW,
            RemoteDesktop::{
                WTSRegisterSessionNotification, WTSUnRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION,
            },
            Threading::{RegisterWaitForSingleObject, UnregisterWaitEx, INFINITE, WT_EXECUTEONLYONCE},
        },
        UI::{
            Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK},
            WindowsAndMessaging::*,
        },
    },
};

pub const NOT_SAVED: &str = "Couldn't save your usage. CountLet will try again.";
pub const NEWER: &str = "A newer version of CountLet created this usage data. Update CountLet to continue recording.";
pub const NOT_STARTED: &str = "Couldn't start usage tracking.";

const NO_GLANCE: Report = Report::Glance { today: None, rest: None, focus: None };

const CLASS: PCWSTR = link::TRACKER;
const DAY: i64 = 86_400_000;

// Messages to the hidden window.
const FRONT: u32 = WM_APP + 1;
const PROGRAM_ENDED: u32 = WM_APP + 3;
const HEARD: u32 = WM_APP + 4;
const ORDERS: u32 = WM_APP + 5;
const SESSION: u32 = WM_APP + 6;
const POWER: u32 = WM_APP + 7;
const BROWSER: u32 = WM_APP + 8;

// Its timers.
const PRESENCE: usize = 1;
const WRITE: usize = 2;
const AGAIN: usize = 4;
const SETTLE: usize = 5;
const CARE: usize = 6;

const WRITE_MS: u32 = 60_000;
/// More than all pages of one browser that people open.
const MOST_UNNAMED: usize = 50;
const AGAIN_MS: u32 = 1000;
const SOON_MS: u32 = 100;
/// About a minute. After that, the look that comes with each saving is enough.
const CHECKS: u8 = 60;
const RETURN_MS: u32 = 10_000;
/// As long as the pill can be seen.
const PILL_MS: i64 = 5000;
/// An app that is still open after that wants an answer first.
const CLOSING_MS: i64 = 5000;
/// A Store app can take a few seconds to appear in its frame.
const TRIES: u8 = 5;

thread_local! {
    static WINDOW: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    /// What browsers sent. It does not travel in a message, which any program could fake.
    static NEWS: RefCell<VecDeque<link::News>> = const { RefCell::new(VecDeque::new()) };
    /// What browsers may send, as they are told at once.
    static STATE: Cell<State> = const { Cell::new(State { running: true, sites: false, private: false }) };
}

fn post(window: isize, message: u32, w: usize, l: isize) {
    if window != 0 {
        let _ = unsafe { PostMessageW(Some(HWND(window as *mut c_void)), message, WPARAM(w), LPARAM(l)) };
    }
}

pub fn wake(window: isize) {
    post(window, ORDERS, 0, 0);
}

fn now() -> Now {
    let up = clock::now().as_millis() as i64;
    Now { at: Stamp { wall: clock::utc(), up }, awake: clock::awake().as_millis() as i64 }
}

/// When the user last did something, on the clock of `Stamp::up`.
fn last_input() -> i64 {
    now().at.up - clock::since_input().as_millis() as i64
}

/// Tells the window when a program ends.
struct Ending {
    wait: HANDLE,
    news: *mut (isize, u64),
    /// Must stay open as long as the wait.
    _program: Program,
}

impl Ending {
    fn new(window: isize, run: u64, program: Program) -> Option<Ending> {
        unsafe extern "system" fn ended(news: *mut c_void, _: u8) {
            let (window, run) = *(news as *const (isize, u64));
            post(window, PROGRAM_ENDED, run as usize, 0);
        }
        let handle = program.handle()?;
        let news = Box::into_raw(Box::new((window, run)));
        let mut wait = HANDLE::default();
        let ok = unsafe {
            RegisterWaitForSingleObject(&mut wait, handle, Some(ended), Some(news.cast()), INFINITE, WT_EXECUTEONLYONCE)
        };
        if ok.is_err() {
            drop(unsafe { Box::from_raw(news) });
            return None;
        }
        Some(Ending { wait, news, _program: program })
    }
}

impl Drop for Ending {
    fn drop(&mut self) {
        unsafe {
            // Waits for `ended` if it is running just now.
            if UnregisterWaitEx(self.wait, Some(INVALID_HANDLE_VALUE)).is_ok() {
                drop(Box::from_raw(self.news));
            }
        }
    }
}

struct Hook(HWINEVENTHOOK);

impl Hook {
    fn new() -> Option<Hook> {
        unsafe extern "system" fn news(
            _: HWINEVENTHOOK, _: u32, window: HWND, object: i32, child: i32, _: u32, _: u32,
        ) {
            if object == OBJID_WINDOW.0 && child == 0 {
                post(WINDOW.get().0 as isize, FRONT, 0, window.0 as isize);
            }
        }
        let event = EVENT_SYSTEM_FOREGROUND;
        let hook = unsafe { SetWinEventHook(event, event, None, Some(news), 0, 0, WINEVENT_OUTOFCONTEXT) };
        (!hook.is_invalid()).then_some(Hook(hook))
    }
}

impl Drop for Hook {
    fn drop(&mut self) {
        let _ = unsafe { UnhookWinEvent(self.0) };
    }
}

/// Sent messages can arrive in the middle of other work, so they are only noted here.
unsafe extern "system" fn on_message(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_WTSSESSION_CHANGE => post(window.0 as isize, SESSION, w.0, 0),
        WM_POWERBROADCAST => post(window.0 as isize, POWER, w.0, 0),
        WM_COPYDATA => {
            let Some(news) = link::read(w, l) else { return LRESULT(0) };
            NEWS.with_borrow_mut(|n| n.push_back(news));
            post(window.0 as isize, BROWSER, 0, 0);
            return LRESULT(STATE.get().number() as isize);
        }
        // CountLet's other window ends the program.
        WM_CLOSE => {}
        _ => return DefWindowProcW(window, message, w, l),
    }
    LRESULT(1)
}

fn hidden_window() -> windows::core::Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None)?.into();
        let class =
            WNDCLASSW { lpfnWndProc: Some(on_message), hInstance: instance, lpszClassName: CLASS, ..Default::default() };
        // Fails harmlessly when tracking is turned on for the second time.
        RegisterClassW(&class);
        let style = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        // Message-only windows are not told about sleep.
        CreateWindowExW(style, CLASS, CLASS, WS_POPUP, 0, 0, 0, 0, None, None, Some(instance), None)
    }
}

/// Ends when it is ordered to.
pub fn run(path: PathBuf, tell: impl Fn(Report), orders: Receiver<Order>, place: &AtomicIsize) {
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    match hidden_window() {
        Ok(window) => {
            WINDOW.set(window);
            place.store(window.0 as isize, Ordering::SeqCst);
            unsafe {
                let _ = WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION);
            }
            let front = Hook::new();
            if front.is_none() {
                diag::failed(Problem::UsageStart, 0);
                tell(Report::Trouble(Some(NOT_STARTED)));
            }
            Thread::new(window, path, tell, orders).work();
            drop(front);
            place.store(0, Ordering::SeqCst);
            WINDOW.set(HWND::default());
            unsafe {
                let _ = WTSUnRegisterSessionNotification(window);
                let _ = DestroyWindow(window);
            }
            link::tell_relays();
        }
        Err(e) => {
            diag::failed(Problem::UsageStart, e.code().0);
            tell(Report::Trouble(Some(NOT_STARTED)));
        }
    }
    if com {
        unsafe { CoUninitialize() };
    }
}

struct Thread<T> {
    window: HWND,
    path: PathBuf,
    tell: T,
    orders: Receiver<Order>,
    watcher: Watcher,
    /// Settings have arrived, so it is known what may be recorded.
    ready: bool,
    /// A break covers the screens, so no app is used.
    in_break: bool,
    store: Option<Store>,
    endings: HashMap<u64, Ending>,
    browsers: Browsers,
    /// The window that was last seen in front.
    front: HWND,
    /// The window that was in front at the last look, of whatever kind.
    seen: HWND,
    /// A window that Windows announced but that is not in front yet, and how often that was checked.
    announced: Option<(isize, u8)>,
    tries: u8,
    listening: bool,
    /// What was reported last. Nothing yet at first, because the page may still show an old problem.
    trouble: Option<Option<&'static str>>,
    /// The day on which old rows were last deleted.
    tidied: i64,
    health: HealthSettings,
    care: Care,
    /// The day that `care` counts, and whether it must read the database first.
    day: i64,
    stale: bool,
    /// How many ends of the watcher `care` knows.
    stops: u64,
    /// The app for which the pill was shown, and when.
    pill: Option<(String, i64)>,
    /// What was told to be covered: website or app, its name, and the window.
    covers: Vec<(bool, String, isize)>,
    /// Works once there was something to make quiet.
    hush: Option<Hush>,
    /// The sites whose tabs are to be quiet.
    quiet: Vec<String>,
    /// The focus that is running, and the window that belonged to it and was in front last.
    focus: Option<(Focus, FocusList)>,
    focus_window: isize,
    /// What each browser connection was told.
    wished: HashMap<isize, Wishes>,
    /// The pages of browsers that were seen and for which nobody has said yet where their time counts.
    unnamed: BTreeSet<String>,
    /// The window under a pause screen that was asked to close, and until when its app has its sound back.
    closing: Option<(isize, i64)>,
}

impl<T: Fn(Report)> Thread<T> {
    fn new(window: HWND, path: PathBuf, tell: T, orders: Receiver<Order>) -> Self {
        Thread {
            window,
            path,
            tell,
            orders,
            watcher: Watcher::new(UsageSettings::default()),
            ready: false,
            in_break: false,
            store: None,
            endings: HashMap::new(),
            browsers: Browsers::default(),
            front: HWND::default(),
            seen: HWND::default(),
            announced: None,
            tries: 0,
            listening: false,
            trouble: None,
            tidied: 0,
            health: HealthSettings::default(),
            care: Care::default(),
            day: 0,
            stale: true,
            stops: 0,
            pill: None,
            covers: Vec::new(),
            hush: None,
            quiet: Vec::new(),
            focus: None,
            focus_window: 0,
            wished: HashMap::new(),
            unnamed: BTreeSet::new(),
            closing: None,
        }
    }

    fn work(&mut self) {
        if self.obey() {
            return;
        }
        self.attend();
        let mut m = MSG::default();
        while unsafe { GetMessageW(&mut m, None, 0, 0) }.0 > 0 {
            if m.hwnd != self.window {
                unsafe { DispatchMessageW(&m) };
                continue;
            }
            let slept = self.watcher.slept(now());
            match m.message {
                ORDERS => {
                    if self.obey() {
                        return;
                    }
                }
                FRONT => {
                    self.look();
                    // Windows can announce a window well before it comes to the front, and only once.
                    self.announced = Some((m.lParam.0, 0));
                    self.await_announced();
                }
                PROGRAM_ENDED => {
                    let run = m.wParam.0 as u64;
                    self.endings.remove(&run);
                    self.watcher.program_ended(run, now().at);
                    self.look();
                }
                HEARD => {
                    self.listening = false;
                    let next = self.watcher.heard(m.wParam.0 != 0, last_input(), now().at);
                    self.next_look(next);
                }
                SESSION => self.session(m.wParam.0 as u32),
                POWER => self.power(m.wParam.0 as u32),
                BROWSER => {
                    while let Some(news) = NEWS.with_borrow_mut(VecDeque::pop_front) {
                        self.browser(news);
                    }
                }
                WM_TIMER => self.timer(m.wParam.0),
                _ => {
                    unsafe { DispatchMessageW(&m) };
                }
            }
            if slept {
                self.look();
            }
            self.attend();
            self.wish();
        }
    }

    fn set_timer(&self, id: usize, ms: Option<u32>) {
        unsafe {
            match ms {
                Some(ms) => {
                    SetTimer(Some(self.window), id, ms, None);
                }
                None => {
                    let _ = KillTimer(Some(self.window), id);
                }
            }
        }
    }

    fn timer(&mut self, id: usize) {
        match id {
            WRITE => {
                if self.browsers.check(link::exists) {
                    (self.tell)(Report::Browsers(self.browsers.connected()));
                }
                // Also finds a change that Windows did not report.
                self.look();
                self.save();
            }
            AGAIN => {
                self.set_timer(AGAIN, None);
                self.look();
                self.await_announced();
            }
            SETTLE => {
                self.set_timer(SETTLE, None);
                self.browse(true);
            }
            PRESENCE if self.watcher.is_away() => self.look(),
            PRESENCE if self.listening => {
                // The sound system does not answer. That must not keep the user present for ever.
                self.listening = false;
                let next = self.watcher.heard(false, last_input(), now().at);
                self.next_look(next);
            }
            PRESENCE => {
                let next = self.watcher.presence(last_input(), now().at);
                self.next_look(next);
            }
            _ => {}
        }
    }

    fn next_look(&mut self, p: Presence) {
        match p {
            Presence::LookIn(ms) => self.set_timer(PRESENCE, Some(ms.clamp(50, 3_600_000) as u32 + 20)),
            Presence::Away => {
                self.set_timer(PRESENCE, Some(RETURN_MS));
                self.save();
            }
            Presence::Listen => {
                self.set_timer(PRESENCE, Some(RETURN_MS));
                let Some(exe) = self.watcher.exe().map(str::to_owned).filter(|_| !self.listening) else { return };
                let window = self.window.0 as isize;
                let helper = std::thread::Builder::new().name("usage sound".into()).spawn(move || {
                    post(window, HEARD, is_audible(&exe) as usize, 0);
                });
                self.listening = helper.is_ok();
                if !self.listening {
                    self.set_timer(PRESENCE, Some(WRITE_MS));
                }
            }
        }
    }

    /// Looks again as long as the announced window is there but not in front.
    fn await_announced(&mut self) {
        let Some((window, checks)) = self.announced else { return };
        let handle = HWND(window as *mut c_void);
        let waits = unsafe { GetForegroundWindow() != handle && IsWindowVisible(handle).as_bool() };
        self.announced = (waits && checks < CHECKS).then_some((window, checks + 1));
        if self.announced.is_some() {
            self.set_timer(AGAIN, Some(if checks == 0 { SOON_MS } else { AGAIN_MS }));
        }
    }

    /// Finds out what is in front now.
    fn look(&mut self) {
        if !self.ready || self.in_break {
            return;
        }
        let input = last_input();
        if self.watcher.is_away() && !self.watcher.returned(input) {
            return;
        }
        let window = unsafe { GetForegroundWindow() };
        let gone = !self.front.is_invalid()
            && window != self.front
            && !unsafe { IsWindowVisible(self.front) }.as_bool();
        let seen = in_front(window);
        let at = now().at;
        let came = std::mem::replace(&mut self.seen, window) != window;
        match seen {
            Seen::App(p) => {
                self.tries = 0;
                if came {
                    self.browsers.came_to_front(&p.exe).into_iter().for_each(link::ask);
                }
                self.front = window;
                let app = App { pid: p.pid, exe: p.exe.clone(), opened: p.opened };
                if self.watcher.exe() != Some(&p.exe) {
                    self.browsers.starts_anew();
                }
                if let Some(run) = self.watcher.front(&app, || p.name(), gone, at) {
                    self.endings.extend(Ending::new(self.window.0 as isize, run, p).map(|e| (run, e)));
                }
            }
            Seen::Shell => self.covered(gone, at),
            Seen::Nothing => {
                self.covered(gone, at);
                if self.tries < TRIES {
                    self.tries += 1;
                    self.set_timer(AGAIN, Some(AGAIN_MS));
                }
            }
        }
        self.browse(false);
        if !self.listening {
            let next = self.watcher.presence(input, at);
            self.next_look(next);
        }
    }

    fn browser(&mut self, news: link::News) {
        let changed = match news.said {
            None => self.browsers.gone(news.relay),
            Some((_, Message::Ask)) if !self.ready => false,
            Some((exe, Message::Ask)) => self.browsers.heard(news.relay, &exe, None),
            Some((exe, Message::Page(page, number))) => {
                self.note_page(&page);
                self.browsers.heard(news.relay, &exe, Some((page, number)))
            }
            Some((exe, Message::Access(private))) => {
                let new = self.browsers.heard(news.relay, &exe, None);
                self.browsers.allows(news.relay, private) || new
            }
            Some((_, Message::Answer(word, category))) => {
                // Any program could send this, so it changes nothing that was not asked.
                if self.open_pages().contains(&word) {
                    (self.tell)(Report::PageAnswer(word, category));
                }
                false
            }
            Some((_, Message::Left(number))) => {
                self.browsers.left(news.relay, number);
                false
            }
        };
        if changed {
            (self.tell)(Report::Browsers(self.browsers.connected()));
            let there = self.browsers.relays();
            self.wished.retain(|r, _| there.contains(r));
        }
        self.browse(false);
    }

    fn note_page(&mut self, page: &Page) {
        let settings = self.watcher.settings();
        if let Page::Shown(shown @ Shown::Page(word)) = page {
            if settings.records(shown) && settings.pages.category(word).is_none() && self.unnamed.len() < MOST_UNNAMED {
                self.unnamed.insert(word.clone());
            }
        }
    }

    /// The pages of browsers about which only the user can say where their time counts.
    fn open_pages(&self) -> BTreeSet<String> {
        let names = &self.watcher.settings().pages;
        let all = self.unnamed.iter().chain(names.later());
        all.filter(|w| names.category(w).is_none()).cloned().collect()
    }

    /// Notes what the browser in front shows.
    fn browse(&mut self, asked: bool) {
        let exe = self.watcher.exe().map(str::to_owned);
        // The taskbar or a menu of Windows may cover the browser for a moment.
        let settled = asked && matches!(behind(unsafe { GetForegroundWindow() }), Seen::App(p) if Some(&p.exe) == exe.as_ref());
        let front = window::whole_app(self.front);
        // Looked at only with the user's consent.
        let marked = self.watcher.settings().private && exe.as_deref().is_some_and(|exe| group::is_private(front, exe));
        if let Some(exe) = exe.as_deref().filter(|_| window::whole_app(unsafe { GetForegroundWindow() }) == front) {
            self.browsers.is_shown_in(front.0 as isize, exe);
        }
        match self.browsers.now(exe.as_deref(), marked, settled, now().at) {
            Showing::Known(shown, since) => self.watcher.shows(shown, since),
            // Once is enough: a change of window starts it again.
            Showing::Unsure if asked => {}
            Showing::Unsure => self.set_timer(SETTLE, Some(SETTLE_MS)),
        }
    }

    // ---- Health reminders ----

    /// Tells the reminders and the focus what is in front, and the user what is due.
    fn attend(&mut self) {
        if !self.ready || !self.health.is_active() && self.focus.is_none() {
            return;
        }
        let care = if self.health.is_active() { self.attend_to_care() } else { None };
        let next = care.into_iter().chain(self.attend_to_focus()).min();
        self.set_timer(CARE, next.map(|ms| ms.clamp(10, 3_600_000) as u32));
    }

    /// Gives after how many milliseconds to look again.
    fn attend_to_focus(&mut self) -> Option<i64> {
        let (health, exe, window) = (&self.health, self.watcher.exe(), self.front);
        let (focus, _) = self.focus.as_mut()?;
        // A look into CountLet is neither with the targets nor away from them.
        let (front, up) = (self.watcher.in_front().filter(|_| !self.watcher.is_own()), now().at.up);
        if front.as_ref().is_some_and(|f| focus.is_target(f)) {
            self.focus_window = window.0 as isize;
        }
        focus.front(front.as_ref(), up);
        let held = || !health.passes.contains(&Alert::Focus) && quiet::is_on(health, exe, window);
        let (notice, next) = focus.look(up, held);
        let over = matches!(notice, Some(FocusNotice::Over { .. }));
        if let Some(n) = notice {
            (self.tell)(Report::FocusNotice(n, self.focus_window));
        }
        if over {
            self.begin_focus(None);
        }
        (!over).then_some(next)
    }

    fn begin_focus(&mut self, list: Option<FocusList>) {
        let was = self.focus.is_some();
        self.focus = list.map(|l| (Focus::start(l.clone(), now().at.up), l));
        self.focus_window = 0;
        if was || self.focus.is_some() {
            self.tell_focus();
        }
        if self.focus.is_none() && !self.health.is_active() {
            self.set_timer(CARE, None);
        }
    }

    fn tell_focus(&mut self) {
        let up = now().at.up;
        (self.tell)(Report::Focus(self.focus.as_mut().map(|(f, _)| f.going(up))));
    }

    /// Gives after how many milliseconds to look again.
    fn attend_to_care(&mut self) -> Option<i64> {
        let t = now();
        let today = clock::day_start();
        let before = std::mem::replace(&mut self.day, today);
        if before != today {
            self.stale = true;
            self.care.new_day();
        }
        let (stops, over) = self.watcher.stops();
        if std::mem::replace(&mut self.stops, stops) != stops {
            self.care.stop(over);
        }
        if std::mem::take(&mut self.stale) {
            self.count_today(t);
        }
        match self.watcher.in_front() {
            Some(f) => self.care.front(f, t.at.up),
            None => self.care.stop(t.at.up),
        }
        let gone = |(app, since): &(String, i64)| Some(app.as_str()) != self.watcher.exe() && t.at.up - since < PILL_MS;
        if self.pill.as_ref().is_some_and(gone) {
            self.pill = None;
            (self.tell)(Report::PillOver);
        }
        let m = Moment { up: t.at.up, wall: t.at.wall, of_day: i64::from(clock::secs_of_day()) * 1000 };
        let (health, exe, front) = (&self.health, self.watcher.exe(), self.front);
        let step = self.care.look(m, clock::since_input().as_millis() as i64, || quiet::is_on(health, exe, front));
        if let Some(secs) = step.spent {
            self.pill = self.watcher.exe().map(|exe| (exe.to_owned(), t.at.up));
            (self.tell)(Report::Pill { secs, window: self.front.0 as isize });
        }
        self.quiet = quiet_sites(&step.covers, step.lifted, self.watcher.in_front().and_then(|f| f.site));
        self.cover(if step.lifted { Vec::new() } else { step.covers });
        self.closing = self.closing.filter(|(_, until)| t.at.up < *until);
        self.hush();
        if let Some(n) = step.notice {
            (self.tell)(Report::Notice(n));
        }
        step.next.into_iter().chain(self.closing.map(|(_, until)| until - t.at.up)).min()
    }

    /// Only what is under a pause screen becomes quiet. It stays so until that may be used again.
    fn hush(&mut self) {
        let apps: Vec<isize> = self.covers.iter().filter(|c| !c.0).map(|c| c.2).collect();
        if self.hush.is_none() {
            let Some(file) = self.path.parent().map(hush::file_in) else { return };
            if apps.is_empty() && !file.exists() {
                return;
            }
            self.hush = Hush::start(file);
        }
        let scene = match self.watcher.in_front() {
            None => Scene::default(),
            Some(f) => {
                let in_front = self.covers.iter().any(|c| !c.0 && c.1.eq_ignore_ascii_case(&f.exe));
                // Windows would open an app muted if it closes muted.
                let closing = self.closing.map(|(w, _)| w);
                let leaves = closing.and_then(|w| match behind(HWND(w as *mut c_void)) {
                    Seen::App(p) => Some(p.exe),
                    _ => None,
                });
                let open = leaves.into_iter().chain((!in_front).then_some(f.exe)).collect();
                Scene { covered: apps.into_iter().filter(|w| Some(*w) != closing).collect(), open, in_front }
            }
        };
        if let Some(h) = &mut self.hush {
            h.show(scene);
        }
    }

    /// Tells every browser what it has to know, when that has changed. One that did not hear it is told again.
    fn wish(&mut self) {
        let names = &self.watcher.settings().pages;
        let wishes = Wishes {
            parts: self.parts(),
            quiet: self.quiet.clone(),
            asks: self.open_pages().into_iter().collect(),
            later: names.later().cloned().collect(),
            pages: names.categories(),
        };
        for relay in self.browsers.relays() {
            let old = self.wished.get(&relay);
            // It may have muted tabs for an earlier CountLet, so it hears even that there is nothing.
            if old != Some(&wishes) && link::wish(relay, &wishes) {
                self.wished.insert(relay, wishes.clone());
            }
        }
    }

    /// The parts of websites that the user has named.
    fn parts(&self) -> Vec<String> {
        let limits = self.health.limits.iter().filter(|l| self.health.on && l.site && l.name.contains('/'));
        let tracked = self.watcher.settings().addresses.iter();
        let focus = self.focus.iter().flat_map(|(_, l)| &l.targets).filter(|t| t.site && t.name.contains('/'));
        let all: BTreeSet<_> =
            limits.map(|l| l.name.clone()).chain(tracked.cloned()).chain(focus.map(|t| t.name.clone())).collect();
        all.into_iter().collect()
    }

    /// Nothing is covered any more, whatever is in front.
    fn give_sound_back(&mut self) {
        self.quiet.clear();
        self.wish();
        if let Some(h) = self.hush.take() {
            h.end();
        }
    }

    /// Finds the windows that belong under a pause screen. Tells it only when something changes.
    fn cover(&mut self, covers: Vec<Cover>) {
        let mut all = Vec::new();
        if !covers.is_empty() {
            let was = std::mem::take(&mut self.covers);
            // One on another virtual desktop keeps its pause screen.
            let hidden = |w: HWND| was.iter().any(|c| c.2 == w.0 as isize);
            self.browsers.keep_windows(link::exists);
            each_window(hidden, |window, p| {
                let id = window.0 as isize;
                let excepted = self.watcher.settings().is_excepted(&p.exe);
                if let Some(c) = cover_of(&covers, &p.exe, self.browsers.site_in(id)).filter(|_| !excepted) {
                    all.push((c.clone(), id));
                }
            });
            self.covers = was;
        }
        // Another order of the windows is no change.
        all.sort_by_key(|(_, window)| *window);
        let new: Vec<_> = all.iter().map(|(c, window)| (c.site, c.name.clone(), *window)).collect();
        if self.covers != new {
            self.covers = new;
            (self.tell)(Report::Covers(all));
        }
    }

    /// Everything of today, also from before CountLet was opened.
    fn count_today(&mut self, t: Now) {
        self.save();
        if self.store.is_none() && self.path.exists() {
            // There was nothing to write, for example because only the desktop is in front.
            let done = self.try_save(last_input());
            self.report(done);
        }
        let (from, to) = (self.day, clock::day_after(self.day));
        let Some(mut rows) = self.store.as_ref().and_then(|s| s.read(from, to).ok()) else {
            self.stale = self.path.exists();
            return;
        };
        rows.hide(self.watcher.settings());
        let stretch = stretch(&rows, t.at.wall);
        report::clip(&mut rows.spans, &mut rows.stays, from, to);
        let mut apps = HashMap::new();
        for s in &rows.spans {
            if let Some(app) = s.app {
                *apps.entry(rows.apps[app].exe.to_lowercase()).or_default() += s.stop - s.start;
            }
        }
        let mut sites = HashMap::new();
        for s in &rows.stays {
            if let Shown::Site(name) = &rows.sites[s.site] {
                *sites.entry(name.clone()).or_default() += s.stop - s.start;
            }
        }
        self.care.seed(apps, sites, stretch, t.at.up);
    }

    fn mind(&mut self, s: HealthSettings) {
        if !self.health.is_active() {
            self.care = Care::default();
            self.stale = true;
        }
        self.care.set(s.clone());
        self.health = s;
        if !self.health.is_active() {
            self.set_timer(CARE, None);
            self.cover(Vec::new());
            self.give_sound_back();
        }
    }

    fn take_break(&mut self, on: bool) {
        self.in_break = on;
        if on {
            self.watcher.finish(Ended::Switched, now().at);
        }
        self.look();
    }

    fn covered(&mut self, gone: bool, at: Stamp) {
        self.watcher.covered(gone, at);
        if gone {
            self.front = HWND::default();
        }
    }

    fn session(&mut self, change: u32) {
        match change {
            WTS_SESSION_LOCK | WTS_CONSOLE_DISCONNECT | WTS_REMOTE_DISCONNECT => {
                diag::did(Deed::Locked);
                self.watcher.locked(true, now().at);
                self.save();
                for id in [PRESENCE, WRITE, AGAIN] {
                    self.set_timer(id, None);
                }
            }
            WTS_SESSION_UNLOCK | WTS_CONSOLE_CONNECT | WTS_REMOTE_CONNECT => {
                diag::did(Deed::Unlocked);
                self.watcher.locked(false, now().at);
                self.set_timer(WRITE, Some(WRITE_MS));
                self.look();
            }
            _ => {}
        }
    }

    fn power(&mut self, change: u32) {
        match change {
            PBT_APMSUSPEND => {
                self.watcher.sleeps(now().at);
                self.save();
            }
            PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => {
                self.watcher.woke(now().at);
                self.look();
            }
            _ => {}
        }
    }

    /// Carries out the interface's orders. True when it was the last one.
    fn obey(&mut self) -> bool {
        loop {
            match self.orders.try_recv() {
                Ok(Order::Set(s)) => self.change(s),
                Ok(Order::Care(s)) => self.mind(s),
                Ok(Order::Reply(a)) => self.care.reply(&a, now().at.up),
                Ok(Order::Focus(list)) => self.begin_focus(list),
                Ok(Order::Break(on)) => self.take_break(on),
                Ok(Order::Closing(window)) => self.closing = Some((window, now().at.up + CLOSING_MS)),
                Ok(Order::Ask(a)) => self.answer(a),
                Ok(Order::End(why)) => {
                    self.cover(Vec::new());
                    self.begin_focus(None);
                    self.give_sound_back();
                    self.watcher.finish(why, now().at);
                    self.save_last();
                    return true;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return false,
                // The interface is gone without a word.
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.give_sound_back();
                    self.watcher.finish(Ended::Quit, now().at);
                    self.save_last();
                    return true;
                }
            }
        }
    }

    fn change(&mut self, s: UsageSettings) {
        let keep_changed = self.ready && s.keep != self.watcher.settings().keep;
        self.stale |= s != *self.watcher.settings();
        let state = State { running: true, sites: s.sites, private: s.private };
        self.watcher.change(s, now().at);
        if STATE.replace(state) != state || !self.ready {
            link::tell_relays();
        }
        if !std::mem::replace(&mut self.ready, true) {
            self.watcher.slept(now());
            self.set_timer(WRITE, Some(WRITE_MS));
        }
        if keep_changed {
            self.tidied = 0;
        }
        self.look();
    }

    /// Opens the database if needed and writes everything new.
    fn save(&mut self) {
        self.save_as(last_input());
    }

    /// For the end: nothing can be dated back any more.
    fn save_last(&mut self) {
        self.save_as(i64::MAX);
    }

    fn save_as(&mut self, sure: i64) {
        if self.watcher.has_news() {
            let done = self.try_save(sure);
            self.report(done);
        }
    }

    fn report(&mut self, done: Result<(), Fault>) -> bool {
        let trouble = done.as_ref().err().map(|f| if f.text.contains("another version") { NEWER } else { NOT_SAVED });
        match &done {
            Ok(()) => {
                diag::works(Problem::UsageSave);
                diag::works(Problem::UsageNewer);
            }
            Err(f) => diag::failed(if trouble == Some(NEWER) { Problem::UsageNewer } else { Problem::UsageSave }, f.code),
        }
        if done.is_err_and(|f| f.is_damage()) {
            // Opening it again sets the damaged file aside.
            self.store = None;
        }
        if self.trouble != Some(trouble) {
            self.trouble = Some(trouble);
            (self.tell)(Report::Trouble(trouble));
        }
        trouble.is_none()
    }

    fn try_save(&mut self, sure: i64) -> Result<(), Fault> {
        let store = match &mut self.store {
            Some(s) => s,
            none => {
                let new = none.insert(Store::open(&self.path)?);
                self.watcher.tell_all_runs();
                new
            }
        };
        let today = clock::day_start();
        if self.tidied != today && store.newest()?.is_some_and(|t| clock::utc() - t > 2 * DAY) {
            // After a long break, or because the date is wrong. Then nothing may be deleted yet.
            self.tidied = today;
        }
        self.watcher.flush(now().at, sure, |r, p, d, b| store.write(r, p, d, b))?;
        if self.tidied != today {
            forget_older(store, self.watcher.settings().keep)?;
            self.tidied = today;
        }
        Ok(())
    }

    /// What was recorded up to this moment. Nothing if it cannot be read, which is told then.
    fn recent(&mut self, reach: Reach) -> Option<Rows> {
        if self.store.is_none() {
            let done = self.try_save(last_input());
            self.report(done);
        }
        let store = self.store.as_ref()?;
        let days = reach.days();
        let (from, to) = (days[0], days[days.len() - 1]);
        let new = self.watcher.show_untold(now().at, last_input(), |r, p, d, _| store.preview((r, p, d), from, to));
        // Another program may hold the database just now. Then the newest minute is missing.
        match new.or_else(|f| if f.is_damage() { Err(f) } else { store.read(from, to) }) {
            Ok(rows) => Some(rows),
            Err(f) => {
                self.report(Err(f));
                None
            }
        }
    }

    fn glance(&mut self) -> Report {
        self.attend();
        let settings = self.watcher.settings().clone();
        let today = self.recent(Reach::Today).map(|mut rows| {
            rows.hide(&settings);
            let days = Reach::Today.days();
            report::clip(&mut rows.spans, &mut rows.stays, days[0], days[1]);
            rows.spans.iter().filter(|s| s.app.is_some()).map(|s| s.stop - s.start).sum()
        });
        let up = now().at.up;
        let rest = if self.health.is_active() { self.care.next_break(up) } else { None };
        Report::Glance { today, rest, focus: self.focus.as_mut().map(|(f, _)| f.going(up).left) }
    }

    fn answer(&mut self, a: Ask) {
        if let Ask::Spent(limits) = &a {
            self.attend();
            let up = now().at.up;
            return (self.tell)(Report::Spent(limits.iter().map(|l| self.care.spent(l, up)).collect()));
        }
        if a == Ask::Glance {
            let glance = self.glance();
            return (self.tell)(glance);
        }
        if a == Ask::Access {
            return self.browsers.relays().into_iter().for_each(link::check);
        }
        if a == Ask::Focus {
            self.attend();
            return self.tell_focus();
        }
        if let Ask::Figures(reach, settings) = &a {
            // Asked every second while the page is open, so nothing is written for it.
            if let Some(rows) = self.recent(*reach) {
                (self.tell)(figures(*reach, rows, settings));
            }
            return;
        }
        let deletes = a.deletes();
        if deletes {
            self.watcher.finish(Ended::Switched, now().at);
        }
        let done = if a == Ask::DeleteAll {
            self.watcher.forget_unwritten(now().at);
            self.store = None;
            delete_all(&self.path).map(|()| Report::Deleted(true))
        } else {
            self.try_save(if deletes { i64::MAX } else { last_input() }).and_then(|()| match &mut self.store {
                Some(store) => answer(store, a),
                None => Err(Fault::new(-1, "no database")),
            })
        };
        match done {
            Ok(r) => {
                self.report(Ok(()));
                (self.tell)(r);
            }
            Err(f) if deletes => {
                diag::failed(Problem::UsageDelete, f.code);
                (self.tell)(Report::Deleted(false));
            }
            Err(f) => {
                self.report(Err(f));
            }
        }
        if deletes {
            self.stale = true;
            self.look();
        }
    }
}

/// The sites whose tabs must be quiet. While the pause screens are only lifted for a moment, the site in front may be
/// heard, but nothing in the background begins to play.
fn quiet_sites(covers: &[Cover], lifted: bool, front: Option<String>) -> Vec<String> {
    let heard = |name: &str| lifted && front.as_deref().is_some_and(|f| is_within(f, name));
    covers.iter().filter(|c| c.site && !heard(&c.name)).map(|c| c.name.clone()).collect()
}

/// How long the user has been at the computer without a break, if they still are.
fn stretch(rows: &Rows, now: i64) -> Option<i64> {
    let mut found: Option<(i64, i64)> = None;
    for s in rows.spans.iter().filter(|s| s.stop > s.start) {
        match &mut found {
            Some((_, stop)) if s.start - *stop < REST => *stop = s.stop.max(*stop),
            _ => found = Some((s.start, s.stop)),
        }
    }
    found.filter(|(_, stop)| now - stop < REST).map(|(start, _)| (now - start).max(0))
}

fn forget_older(store: &mut Store, keep: Keep) -> Result<(), Fault> {
    keep.days().map_or(Ok(()), |days| store.forget_older(clock::utc() - i64::from(days) * DAY))
}

fn answer(store: &mut Store, a: Ask) -> Result<Report, Fault> {
    match a {
        Ask::Figures(reach, settings) => {
            let days = reach.days();
            return Ok(figures(reach, store.read(days[0], days[days.len() - 1])?, &settings));
        }
        Ask::Apps => return Ok(Report::Apps(app_rows(store.apps()?))),
        Ask::Sites => return Ok(Report::Sites(store.sites()?)),
        Ask::Pages => return Ok(Report::Pages(store.pages()?)),
        // Without a running thread no browser is connected.
        Ask::Access => return Ok(Report::Browsers(Vec::new())),
        Ask::Has(d) => {
            let has = store.has(d == Details::Private)?;
            return Ok(Report::Has(d, has));
        }
        Ask::Spent(limits) => return Ok(Report::Spent(vec![0; limits.len()])),
        Ask::Glance => return Ok(NO_GLANCE),
        Ask::Focus => return Ok(Report::Focus(None)),
        Ask::Nights(plan) => return Ok(Report::Nights(last_nights(store, &plan)?)),
        Ask::CorrectNight(day, times, plan) => {
            store.correct_night(day, times)?;
            return Ok(Report::Nights(last_nights(store, &plan)?));
        }
        Ask::HasNights => return Ok(Report::HasNights(!store.nights()?.is_empty())),
        Ask::ForgetNights => store.forget_nights()?,
        Ask::HasAddress(a) => {
            let has = store.has_address(&a)?;
            return Ok(Report::HasAddress(a, has));
        }
        Ask::Rows(table, first, size) => return Ok(Report::Rows(table, store.part(table, first, size)?)),
        Ask::Write(table, path) => return Ok(Report::Written(write(store, table, &path).is_ok())),
        // A part of a website goes with it.
        Ask::ForgetNames(Kind::Sites, names) => store.forget_named(Kind::Sites, |n| names.contains(host(n)))?,
        Ask::ForgetNames(kind, names) => store.forget_named(kind, |n| names.contains(n))?,
        Ask::ForgetAddress(a) => store.forget_address(&a)?,
        Ask::DeleteRow(table, id) => store.delete_row(table, id)?,
        Ask::ForgetDetails(d) => store.forget_details(&d)?,
        Ask::ForgetOlder(keep) => forget_older(store, keep)?,
        Ask::DeleteAll => {}
    }
    Ok(Report::Deleted(true))
}

/// A half written file would look like all of it.
fn write(store: &Store, table: Table, path: &Path) -> std::io::Result<()> {
    let new = path.with_extension("csv.new");
    let mut file = std::io::BufWriter::new(std::fs::File::create(&new)?);
    let done = store.write_csv(table, &mut file).and_then(|()| file.into_inner()?.sync_all());
    let done = done.and_then(|()| std::fs::rename(&new, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    done
}

fn figures(reach: Reach, mut rows: Rows, settings: &UsageSettings) -> Report {
    rows.hide(settings);
    Report::Figures(Box::new(Figures::new(reach, &reach.days(), rows, &settings.pages)))
}

/// While tracking is off. Makes no file.
pub fn answer_alone(path: &Path, a: Ask) -> Report {
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    let deletes = a.deletes();
    let nothing = |a: &Ask| match a {
        Ask::Figures(reach, settings) => figures(*reach, Rows::default(), settings),
        Ask::Apps => Report::Apps(app_rows(Vec::new())),
        Ask::Sites => Report::Sites(Vec::new()),
        Ask::Pages => Report::Pages(Vec::new()),
        Ask::Access => Report::Browsers(Vec::new()),
        Ask::Has(d) => Report::Has(d.clone(), false),
        Ask::Spent(limits) => Report::Spent(vec![0; limits.len()]),
        Ask::Glance => NO_GLANCE,
        Ask::Focus => Report::Focus(None),
        Ask::Nights(_) | Ask::CorrectNight(..) => Report::Nights(Vec::new()),
        Ask::HasNights => Report::HasNights(false),
        Ask::HasAddress(a) => Report::HasAddress(a.clone(), false),
        Ask::Rows(table, ..) => Report::Rows(*table, Part::default()),
        Ask::Write(..) => Report::Written(false),
        _ => Report::Deleted(true),
    };
    let report = if a == Ask::DeleteAll {
        Report::Deleted(delete_all(path).is_ok())
    } else if !path.exists() {
        nothing(&a)
    } else {
        Store::open(path).and_then(|mut s| answer(&mut s, a.clone())).unwrap_or_else(|_| {
            if deletes {
                Report::Deleted(false)
            } else {
                nothing(&a)
            }
        })
    };
    if com {
        unsafe { CoUninitialize() };
    }
    report
}

/// The apps in the database, and those that are open now.
fn app_rows(known: Vec<KnownApp>) -> Vec<AppRow> {
    let mut found: BTreeMap<String, AppRow> =
        known.into_iter().map(|app| (app.exe.to_lowercase(), AppRow { app, recorded: true })).collect();
    each_window(|_| false, |_, p| {
        found
            .entry(p.exe.to_lowercase())
            .or_insert_with(|| AppRow { app: KnownApp { exe: p.exe.clone(), name: p.name() }, recorded: false });
    });
    let mut rows: Vec<_> = found.into_values().filter(|r| !is_part_of_windows(&r.app.exe)).collect();
    rows.sort_by_key(|r| r.app.name.to_lowercase());
    rows
}

/// Windows that Windows itself opens for a question. They are no apps that anybody would choose.
fn is_part_of_windows(exe: &str) -> bool {
    const PARTS: [&str; 6] =
        ["openwith.exe", "pickerhost.exe", "consent.exe", "credentialuibroker.exe", "lockapp.exe", "applicationframehost.exe"];
    PARTS.iter().any(|p| p.eq_ignore_ascii_case(exe))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usage::store::RunInfo;
    use countlet_core::{settings::Limit, usage::Period};

    #[test]
    fn a_covered_website_stays_quiet_in_the_background() {
        let cover = |site, name: &str| Cover { site, name: name.into(), title: String::new(), spent: 0 };
        let all = [cover(true, "a.org"), cover(false, "game.exe"), cover(true, "b.org/x")];
        assert_eq!(quiet_sites(&all, false, Some("m.a.org".into())), ["a.org", "b.org/x"]);
        assert_eq!(quiet_sites(&all, true, Some("m.a.org".into())), ["b.org/x"], "a call: only what is in front may be heard");
        assert_eq!(quiet_sites(&all, true, None).len(), 2);
        assert!(quiet_sites(&[], false, None).is_empty());
    }

    #[test]
    fn questions_of_windows_are_no_apps() {
        let app = |exe: &str| KnownApp { exe: exe.into(), name: exe.into() };
        let rows = app_rows(vec![app("OpenWith.exe"), app("a-test-app.exe")]);
        assert!(rows.iter().any(|r| r.app.exe == "a-test-app.exe"));
        assert!(rows.iter().all(|r| r.app.exe != "OpenWith.exe"));
    }

    #[test]
    fn a_focus_is_followed_until_its_end() {
        let told = std::rc::Rc::new(RefCell::new(Vec::new()));
        let said = told.clone();
        let (_order, orders) = std::sync::mpsc::channel();
        let mut t = Thread::new(HWND::default(), PathBuf::new(), move |r| said.borrow_mut().push(r), orders);
        t.ready = true;
        // Whoever runs the tests may be on a call just now.
        t.health.passes.insert(Alert::Focus);
        let to = |exe: &str| App { pid: 1, exe: exe.into(), opened: Some(1) };
        let list = |mins| {
            let mut l = FocusList { mins, away_secs: 0, ..Default::default() };
            l.add(countlet_core::focus::Target { site: false, name: "a.exe".into(), title: "A".into() });
            l
        };
        t.begin_focus(None);
        assert!(told.take().is_empty(), "there was none");
        t.begin_focus(Some(list(60)));
        assert!(matches!(told.take()[..], [Report::Focus(Some(_))]));
        let see = |t: &mut Thread<_>, exe: &str| {
            t.watcher.front(&to(exe), || exe.into(), false, now().at);
            t.attend();
            std::thread::sleep(std::time::Duration::from_millis(3));
            t.attend();
        };
        see(&mut t, "a.exe");
        assert!(told.take().is_empty(), "nobody is reminded of what they do");
        see(&mut t, "b.exe");
        assert!(matches!(told.take().first(), Some(Report::FocusNotice(FocusNotice::Away { .. }, _))));
        // A look into CountLet, for example at the focus itself, is not away from it.
        t.begin_focus(Some(list(60)));
        see(&mut t, "a.exe");
        told.take();
        let own = App { pid: std::process::id(), exe: "CountLet.exe".into(), opened: Some(1) };
        t.watcher.front(&own, || "CountLet".into(), false, now().at);
        t.attend();
        std::thread::sleep(std::time::Duration::from_millis(3));
        t.attend();
        assert!(told.take().is_empty());
        t.begin_focus(Some(list(0)));
        told.take();
        t.attend();
        assert!(matches!(told.take()[..], [Report::FocusNotice(FocusNotice::Over { .. }, _), Report::Focus(None)]));
        assert!(t.focus.is_none());
    }

    #[test]
    fn a_break_belongs_to_no_app() {
        let (_order, orders) = std::sync::mpsc::channel();
        let mut t = Thread::new(HWND::default(), PathBuf::new(), |_| {}, orders);
        t.ready = true;
        t.watcher.front(&App { pid: 1, exe: "a.exe".into(), opened: Some(1) }, || "A".into(), false, now().at);
        t.take_break(true);
        assert_eq!(t.watcher.exe(), None);
        // Whatever window comes to the front meanwhile.
        t.look();
        assert_eq!(t.watcher.exe(), None);
        t.take_break(false);
        assert!(!t.in_break);
    }

    /// Such as when CountLet opens with Windows: only the desktop is there, so there is nothing to write.
    #[test]
    fn earlier_use_counts_even_if_no_app_is_in_front_at_first() {
        let dir = std::env::temp_dir().join(format!("countlet-early-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("usage.db");
        let limit = Limit { site: false, name: "a.exe".into(), title: "A".into(), mins: 15, ..Default::default() };
        let (_order, orders) = std::sync::mpsc::channel();
        let mut t = Thread::new(HWND::default(), path.clone(), |_| {}, orders);
        t.day = clock::day_start();
        t.count_today(now());
        assert!(!path.exists(), "looking makes no file");

        let run = RunInfo { id: 1, exe: "A.exe".into(), name: "A".into(), opened: 0, closed: None };
        let used = Period { key: 1, start: t.day, stop: t.day + 1000, run: Some(1), ended: Ended::Switched };
        Store::open(&path).unwrap().write(&[run], &[used], &[], &[]).unwrap();
        t.count_today(now());
        assert_eq!(t.care.spent(&limit, now().at.up), 1000);

        // While the file cannot be read, it stays to be done.
        (t.store, t.stale) = (None, false);
        t.path = dir.clone();
        t.count_today(now());
        assert!(t.stale);
        drop(t);
        std::fs::remove_dir_all(dir).ok();
    }
}
