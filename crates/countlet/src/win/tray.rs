//! What Slint does not offer for the icon beside the clock. Slint makes a hidden window for it, a little after it is asked to.

use super::hub::{tell, News};
use std::cell::Cell;
use windows::{
    core::{w, BOOL},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::Threading::GetCurrentThreadId,
        UI::{
            Shell::{DefSubclassProc, SetWindowSubclass, Shell_NotifyIconGetRect, NOTIFYICONIDENTIFIER},
            WindowsAndMessaging::*,
        },
    },
};

const FROM_ICON: u32 = WM_APP + 1;
/// The number that Slint gives its icon.
const ICON: u32 = 1;

/// Slint can only answer a right click with a plain menu of Windows. This takes over the right click and returns
/// whether that worked; until then the plain menu stays. It also hears when the mouse points at the icon.
pub fn watch() -> bool {
    pretend!(|d| d.tray_window.get());
    find().is_some_and(|h| unsafe { SetWindowSubclass(h, Some(on_tray), 3, 0) }.as_bool())
}

/// Whether Windows has the icon. It can refuse a new one while it is busy, and nobody is told.
pub fn is_shown() -> bool {
    pretend!(|d| d.tray_icon.get());
    let Some(h) = find() else { return false };
    let id = NOTIFYICONIDENTIFIER { cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32, hWnd: h, uID: ICON, ..Default::default() };
    unsafe { Shell_NotifyIconGetRect(&id) }.is_ok()
}

/// Slint adds the icon again when it hears that there is a new taskbar. Only its own window is told so.
pub fn add_again() {
    pretend!(|d| d.tray_added.set(d.tray_added.get() + 1));
    if let Some(h) = find() {
        unsafe {
            let _ = PostMessageW(Some(h), RegisterWindowMessageW(w!("TaskbarCreated")), WPARAM(0), LPARAM(0));
        }
    }
}

fn find() -> Option<HWND> {
    unsafe extern "system" fn look(h: HWND, found: LPARAM) -> BOOL {
        let mut name = [0; 32];
        let n = unsafe { GetClassNameW(h, &mut name) } as usize;
        if String::from_utf16_lossy(&name[..n]) == "SlintSystemTrayWindow" {
            unsafe { *(found.0 as *mut Option<HWND>) = Some(h) };
        }
        true.into()
    }
    let mut tray: Option<HWND> = None;
    unsafe {
        let _ = EnumThreadWindows(GetCurrentThreadId(), Some(look), LPARAM(&raw mut tray as isize));
    }
    tray
}

unsafe extern "system" fn on_tray(h: HWND, msg: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    thread_local!(static TOLD: Cell<u64> = const { Cell::new(0) });
    // This comes with every movement, but what the tip says changes only slowly.
    if msg == FROM_ICON && l.0 as u32 & 0xFFFF == WM_MOUSEMOVE {
        let now = super::clock::now().as_secs();
        if TOLD.replace(now) != now {
            tell(News::TrayPointed);
        }
    }
    if msg == FROM_ICON && matches!(l.0 as u32 & 0xFFFF, WM_RBUTTONUP | WM_CONTEXTMENU) {
        tell(News::TrayRightClick);
        return LRESULT(0);
    }
    unsafe { DefSubclassProc(h, msg, w, l) }
}
