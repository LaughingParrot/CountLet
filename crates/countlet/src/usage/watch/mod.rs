//! The usage thread. It listens to Windows through a hidden window and writes about once a minute.

use super::{browsers::Browsers, store::Store, watcher::{App, Presence, Watcher}, locked, Order, Report, Shown};
use crate::{diag, win::{audible::is_audible, call, com::Com, hush::Hush, link, program::{in_front, Seen}}};
use countlet_core::{
    browser::{State, Wishes},
    care::{Care, Warning},
    focus::{Focus, FocusList},
    health::Problem,
    log::Deed,
    settings::{HealthSettings, UsageSettings},
    usage::{Ended, Stamp},
};
use events::{hidden_window, last_input, now, post, Ending, Hook, BROWSER, FRONT, HEARD, ORDERS, POWER, PROGRAM_ENDED, SESSION, STATE, WINDOW};
use std::{
    collections::HashMap,
    ffi::c_void,
    path::PathBuf,
    sync::{atomic::{AtomicIsize, Ordering}, mpsc::Receiver},
};
use windows::Win32::{
    Foundation::HWND,
    System::{
        RemoteDesktop::{WTSRegisterSessionNotification, WTSUnRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION},
    },
    UI::WindowsAndMessaging::*,
};

mod answers;
mod browse;
mod care;
mod events;
mod saving;

pub use answers::answer_alone;
pub use events::wake;

pub const NOT_SAVED: &str = "Couldn't save your usage. CountLet will try again.";
pub const NEWER: &str = "A newer version of CountLet created this usage data. Update CountLet to continue recording.";
pub const NOT_STARTED: &str = "Couldn't start usage tracking.";

const DAY: i64 = 86_400_000;

// Its timers.
const PRESENCE: usize = 1;
const WRITE: usize = 2;
const AGAIN: usize = 4;
const SETTLE: usize = 5;
const CARE: usize = 6;

const WRITE_MS: u32 = 60_000;
const AGAIN_MS: u32 = 1000;
const SOON_MS: u32 = 100;
/// About a minute. After that, the look that comes with each saving is enough.
const CHECKS: u8 = 60;
const RETURN_MS: u32 = 10_000;
/// An app that is still open after that wants an answer first.
const CLOSING_MS: i64 = 5000;
/// A Store app can take a few seconds to appear in its frame.
const TRIES: u8 = 5;

/// Ends when it is ordered to.
pub fn run(path: PathBuf, tell: impl Fn(Report), orders: Receiver<Order>, place: &AtomicIsize, shown: Shown, failed: &std::sync::atomic::AtomicBool) {
    let _com = Com::shared();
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
            Thread::new(window, path, tell, orders, shown.clone()).work();
            locked(&shown).clear();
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
            failed.store(true, Ordering::SeqCst);
            diag::failed(Problem::UsageStart, e.code().0);
            tell(Report::Trouble(Some(NOT_STARTED)));
            // Keep answering accepted requests until the next settings sync retries tracking.
            for order in orders {
                match order {
                    Order::Ask(a) => tell(answer_alone(&path, a)),
                    Order::End(_) => break,
                    _ => {}
                }
            }
        }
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
    /// The settings of the health reminders have come once.
    minded: bool,
    store: Option<Store>,
    endings: HashMap<u64, Ending>,
    browsers: Browsers,
    /// The websites of its windows, for others to read.
    shown: Shown,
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
    /// When each repeating reminder comes, as it was told last.
    ahead: [Option<i64>; 2],
    /// What was told to be paused soon.
    warning: Option<Warning>,
    /// Works once there was something to make quiet.
    hush: Option<Hush>,
    /// The sites whose tabs are to be quiet.
    quiet: Vec<String>,
    /// The focus that is running, and the window that belonged to it and was in front last.
    focus: Option<(Focus, FocusList)>,
    focus_window: isize,
    /// What each browser connection was told.
    wished: HashMap<isize, Wishes>,
    /// The page of the browser in front, and its window, if nobody has said yet where its time counts.
    unnamed: Option<(String, isize)>,
    /// The window under a pause screen that was asked to close, and until when its app has its sound back.
    closing: Option<(isize, i64)>,
    /// Whether the user is in a call. Nothing until that is known.
    call: fn() -> Option<bool>,
}

impl<T: Fn(Report)> Thread<T> {
    fn new(window: HWND, path: PathBuf, tell: T, orders: Receiver<Order>, shown: Shown) -> Self {
        Thread {
            window,
            path,
            tell,
            orders,
            watcher: Watcher::new(UsageSettings::default()),
            ready: false,
            in_break: false,
            minded: false,
            store: None,
            endings: HashMap::new(),
            browsers: Browsers::default(),
            shown,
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
            ahead: [None; 2],
            warning: None,
            hush: None,
            quiet: Vec::new(),
            focus: None,
            focus_window: 0,
            wished: HashMap::new(),
            unnamed: None,
            closing: None,
            call: call::known,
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
                BROWSER => self.hear_browsers(),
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
                // Those of closed windows go too, because Windows uses their numbers again.
                self.browsers.keep_windows(link::exists);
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
                (self.tell)(Report::Locked);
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
                Ok(Order::Call(on)) => self.call_changed(on),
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
}

#[cfg(test)]
mod tests;
