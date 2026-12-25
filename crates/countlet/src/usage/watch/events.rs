//! What Windows tells the usage thread, through a hidden window that it cannot miss.

use crate::win::{clock, link, program::Program};
use countlet_core::{browser::State, usage::Stamp};
use super::super::watcher::Now;
use std::{cell::{Cell, RefCell}, collections::VecDeque, ffi::c_void};
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM, LRESULT, WPARAM},
        System::{
            LibraryLoader::GetModuleHandleW,
            Threading::{RegisterWaitForSingleObject, UnregisterWaitEx, INFINITE, WT_EXECUTEONLYONCE},
        },
        UI::{
            Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK},
            WindowsAndMessaging::*,
        },
    },
};

const CLASS: PCWSTR = link::TRACKER;

// Messages to the hidden window.
pub(super) const FRONT: u32 = WM_APP + 1;
pub(super) const PROGRAM_ENDED: u32 = WM_APP + 3;
pub(super) const HEARD: u32 = WM_APP + 4;
pub(super) const ORDERS: u32 = WM_APP + 5;
pub(super) const SESSION: u32 = WM_APP + 6;
pub(super) const POWER: u32 = WM_APP + 7;
pub(super) const BROWSER: u32 = WM_APP + 8;

pub(super) fn post(window: isize, message: u32, w: usize, l: isize) {
    if window != 0 {
        let _ = unsafe { PostMessageW(Some(HWND(window as *mut c_void)), message, WPARAM(w), LPARAM(l)) };
    }
}

pub fn wake(window: isize) {
    post(window, ORDERS, 0, 0);
}

pub(super) fn now() -> Now {
    let up = clock::now().as_millis() as i64;
    Now { at: Stamp { wall: clock::utc(), up }, awake: clock::awake().as_millis() as i64 }
}

/// When the user last did something, on the clock of `Stamp::up`.
pub(super) fn last_input() -> i64 {
    now().at.up - clock::since_input().as_millis() as i64
}

thread_local! {
    pub(super) static WINDOW: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    /// What browsers sent. It does not travel in a message, which any program could fake.
    pub(super) static NEWS: RefCell<VecDeque<link::News>> = const { RefCell::new(VecDeque::new()) };
    /// What browsers may send, as they are told at once.
    pub(super) static STATE: Cell<State> = const { Cell::new(State { running: true, sites: false, private: false }) };
}

/// Tells the window when a program ends.
pub(super) struct Ending {
    wait: HANDLE,
    news: *mut (isize, u64),
    /// Must stay open as long as the wait.
    _program: Program,
}

impl Ending {
    pub(super) fn new(window: isize, run: u64, program: Program) -> Option<Ending> {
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

pub(super) struct Hook(HWINEVENTHOOK);

impl Hook {
    pub(super) fn new() -> Option<Hook> {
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

pub(super) fn hidden_window() -> windows::core::Result<HWND> {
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
