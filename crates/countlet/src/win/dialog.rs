//! Window behaviour of the settings window: dragging it by its header and recording a shortcut.

use super::hub::{tell, News};
use countlet_core::hotkey::Hotkey;
use std::cell::Cell;
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::ScreenToClient,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        HiDpi::GetDpiForWindow,
        Input::KeyboardAndMouse::*,
        Shell::{DefSubclassProc, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

/// Sizes of the parts of the header, before display scaling.
const SIDEBAR: i32 = 232;
const NAME: i32 = 56;
const BANNER: i32 = 100;
const BUTTONS: i32 = 160;

thread_local! {
    static HOOK: Cell<Option<HHOOK>> = const { Cell::new(None) };
    static RECORDING: Cell<bool> = const { Cell::new(false) };
    /// The recorded key until it is released, so holding it does not also run the new shortcut.
    static HELD: Cell<Option<u16>> = const { Cell::new(None) };
}

/// Receives key presses only between `record(true)` and `record(false)`.
/// A plain key message is not enough: a shortcut owned by another app never arrives as one.
pub fn record(on: bool) {
    RECORDING.set(on);
    if on && HOOK.get().is_none() {
        let hook = unsafe {
            let me = GetModuleHandleW(None).unwrap_or_default();
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), Some(me.into()), 0)
        };
        HOOK.set(hook.ok());
    } else if !on && HELD.get().is_none() {
        unhook();
    }
}

fn unhook() {
    if let Some(h) = HOOK.take() {
        let _ = unsafe { UnhookWindowsHookEx(h) };
    }
}

unsafe extern "system" fn on_key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let key = unsafe { (*(l.0 as *const KBDLLHOOKSTRUCT)).vkCode } as u16;
        let down = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        if HELD.get() == Some(key) {
            if down {
                return LRESULT(1);
            }
            HELD.set(None);
            if !RECORDING.get() {
                unhook();
            }
        } else if down && RECORDING.get() && !is_modifier(key) {
            HELD.set(Some(key));
            tell(News::Key(pressed(key)));
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, w, l) }
}

/// Ctrl, Alt, Shift, Win, and the lock keys, which must keep working.
fn is_modifier(key: u16) -> bool {
    matches!(key, 0x10..=0x12 | 0x14 | 0x5B | 0x5C | 0x90 | 0x91 | 0xA0..=0xA5)
}

pub fn attach(h: HWND) {
    let _ = unsafe { SetWindowSubclass(h, Some(on_message), 2, 0) };
}

/// The empty parts of the header: beside the name, and the banner without its buttons.
fn in_header((x, y): (i32, i32), width: i32) -> bool {
    if x < SIDEBAR {
        (0..NAME).contains(&y) && x >= 0
    } else {
        (0..BANNER).contains(&y) && x < width - BUTTONS
    }
}

fn drags_window(h: HWND, l: LPARAM) -> bool {
    let (mut p, mut r) = (POINT { x: l.0 as i16 as i32, y: (l.0 >> 16) as i16 as i32 }, RECT::default());
    let scaled = |n: i32| n * 96 / (unsafe { GetDpiForWindow(h) } as i32).max(1);
    unsafe {
        let _ = ScreenToClient(h, &mut p);
        let _ = GetClientRect(h, &mut r);
    }
    in_header((scaled(p.x), scaled(p.y)), scaled(r.right))
}

fn pressed(key: u16) -> Hotkey {
    let held = |k: VIRTUAL_KEY| unsafe { GetAsyncKeyState(k.0.into()) } < 0;
    Hotkey {
        ctrl: held(VK_CONTROL),
        alt: held(VK_MENU),
        shift: held(VK_SHIFT),
        win: held(VK_LWIN) || held(VK_RWIN),
        key,
    }
}

unsafe extern "system" fn on_message(h: HWND, msg: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    match msg {
        WM_NCHITTEST if drags_window(h, l) => return LRESULT(HTCAPTION as isize),
        WM_KILLFOCUS if RECORDING.get() => tell(News::KeysLost),
        _ => {}
    }
    unsafe { DefSubclassProc(h, msg, w, l) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_drags_but_its_controls_do_not() {
        for (at, want) in [
            ((60, 28), true),   // the name
            ((90, 92), false),  // General
            ((400, 60), true),  // the status text
            ((750, 60), false), // pause
            ((840, 17), false), // close
            ((400, 120), false),
        ] {
            assert_eq!(in_header(at, 860), want, "{at:?}");
        }
    }
}
