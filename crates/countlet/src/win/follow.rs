//! Tells when another window comes to the front, and when the window under the widget moves or goes away.

use super::hub::{tell, News};
use crate::diag;
use countlet_core::health::Problem;
use std::cell::{Cell, RefCell};
use windows::Win32::{
    Foundation::{GetLastError, HWND},
    UI::{
        Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK},
        WindowsAndMessaging::*,
    },
};

thread_local! {
    static WATCHED: Cell<isize> = const { Cell::new(0) };
    /// Moves come in quick succession. The next one is told only after the last one was handled.
    static TOLD: Cell<bool> = const { Cell::new(false) };
    /// The same for the windows under pause screens.
    static COVERED: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
    static COVER_TOLD: Cell<bool> = const { Cell::new(false) };
}

type Event = unsafe extern "system" fn(HWINEVENTHOOK, u32, HWND, i32, i32, u32, u32);

struct Hook(HWINEVENTHOOK);

impl Hook {
    fn new(events: (u32, u32), place: (u32, u32)) -> Option<Hook> {
        Self::with(on_event, events, place)
    }

    fn with(tell: Event, events: (u32, u32), (process, thread): (u32, u32)) -> Option<Hook> {
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        let h = unsafe { SetWinEventHook(events.0, events.1, None, Some(tell), process, thread, flags) };
        if h.is_invalid() {
            diag::failed(Problem::SnapStart, unsafe { GetLastError() }.0);
            return None;
        }
        Some(Hook(h))
    }
}

impl Drop for Hook {
    fn drop(&mut self) {
        let _ = unsafe { UnhookWinEvent(self.0) };
    }
}

unsafe extern "system" fn on_event(
    _: HWINEVENTHOOK, event: u32, window: HWND, object: i32, child: i32, _: u32, _: u32,
) {
    if object != OBJID_WINDOW.0 || child != 0 {
        return;
    }
    let id = window.0 as isize;
    match event {
        EVENT_SYSTEM_FOREGROUND => tell(News::Front(id)),
        _ if id != WATCHED.get() => {}
        EVENT_OBJECT_LOCATIONCHANGE | EVENT_OBJECT_REORDER => {
            if !TOLD.replace(true) {
                tell(News::Moved(id));
            }
        }
        _ => tell(News::Gone(id)),
    }
}

unsafe extern "system" fn on_cover_event(
    _: HWINEVENTHOOK, _: u32, window: HWND, object: i32, child: i32, _: u32, _: u32,
) {
    let ours = object == OBJID_WINDOW.0 && child == 0 && COVERED.with_borrow(|all| all.contains(&(window.0 as isize)));
    if ours && !COVER_TOLD.replace(true) {
        tell(News::Covered);
    }
}

/// A window under a pause screen.
pub struct Under {
    window: isize,
    _hooks: Vec<Hook>,
}

impl Under {
    pub fn new(window: isize) -> Under {
        COVERED.with_borrow_mut(|all| all.push(window));
        COVER_TOLD.set(false);
        let mut process = 0;
        let thread = unsafe { GetWindowThreadProcessId(HWND(window as *mut _), Some(&mut process)) };
        let events = [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
            (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE),
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
        ];
        let hook = |e| Hook::with(on_cover_event, e, (process, thread));
        Under { window, _hooks: events.into_iter().filter(|_| thread != 0).filter_map(hook).collect() }
    }

    /// The last change was handled.
    pub fn handled() {
        COVER_TOLD.set(false);
    }
}

impl Drop for Under {
    fn drop(&mut self) {
        COVERED.with_borrow_mut(|all| {
            if let Some(i) = all.iter().position(|w| *w == self.window) {
                all.swap_remove(i);
            }
        });
    }
}

/// Every change of the window in front.
pub struct Front(#[allow(dead_code)] Hook);

impl Front {
    pub fn new() -> Option<Front> {
        Hook::new((EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND), (0, 0)).map(Front)
    }
}

/// One window of another app. There is only one at a time.
pub struct Watch(#[allow(dead_code)] Vec<Hook>);

impl Watch {
    pub fn new(window: isize) -> Watch {
        WATCHED.set(window);
        TOLD.set(false);
        let mut process = 0;
        let thread = unsafe { GetWindowThreadProcessId(HWND(window as *mut _), Some(&mut process)) };
        let events = [
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZESTART),
            (EVENT_OBJECT_DESTROY, EVENT_OBJECT_DESTROY),
            (EVENT_OBJECT_HIDE, EVENT_OBJECT_HIDE),
            (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE),
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_CLOAKED),
        ];
        // Without its thread, the hooks would hear every window.
        let hooks = events.into_iter().filter(|_| thread != 0).filter_map(|e| Hook::new(e, (process, thread)));
        Watch(hooks.collect())
    }

    /// The last move was handled.
    pub fn handled() {
        TOLD.set(false);
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        WATCHED.set(0);
    }
}
