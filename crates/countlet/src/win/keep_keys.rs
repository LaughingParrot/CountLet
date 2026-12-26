//! Keeps the keyboard with a break that covers the screens: no typing into the app below, no changing to another one
//! and no closing it. It looks at a key only to decide whether it may pass. Nothing is kept.
//! Ctrl+Alt+Del always works, because Windows gives it to nobody.

use super::{
    call,
    hub::{tell, News},
    window,
};
use std::cell::Cell;
use windows::Win32::{
    Foundation::{LPARAM, LRESULT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_RWIN},
        WindowsAndMessaging::*,
    },
};

thread_local!(static HOOK: Cell<Option<HHOOK>> = const { Cell::new(None) });

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verdict {
    Pass,
    Swallow,
    /// The user wants to end the break.
    Leave,
}

/// `with` says that Alt, Ctrl or Win is held, `ours` that the break has the keyboard.
fn judge(key: u16, down: bool, with: bool, ours: bool) -> Verdict {
    match key {
        // A key that was held when the break began must come up again.
        _ if !down => Verdict::Pass,
        // Esc
        0x1B if !with => Verdict::Leave,
        // Shift, Ctrl and Alt alone do nothing, and the volume belongs to the user.
        0x10..=0x12 | 0xA0..=0xA5 | 0xAD..=0xAF => Verdict::Pass,
        // Tab, Enter and Space reach the buttons of the break.
        0x09 | 0x0D | 0x20 if ours && !with => Verdict::Pass,
        _ => Verdict::Swallow,
    }
}

/// Not in a call, whoever asks.
pub fn start() {
    if call::is_on() {
        return;
    }
    pretend!(|d| d.keys_kept.set(true));
    if HOOK.get().is_none() {
        let hook = unsafe {
            let me = GetModuleHandleW(None).unwrap_or_default();
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), Some(me.into()), 0)
        };
        HOOK.set(hook.ok());
    }
}

pub fn end() {
    pretend!(|d| d.keys_kept.set(false));
    if let Some(h) = HOOK.take() {
        let _ = unsafe { UnhookWindowsHookEx(h) };
    }
}

unsafe extern "system" fn on_key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let k = unsafe { *(l.0 as *const KBDLLHOOKSTRUCT) };
        let down = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        let held = [VK_CONTROL, VK_LWIN, VK_RWIN].iter().any(|k| unsafe { GetAsyncKeyState(k.0.into()) } < 0);
        let with = held || k.flags.contains(LLKHF_ALTDOWN);
        match judge(k.vkCode as u16, down, with, window::ours_in_front()) {
            Verdict::Pass => {}
            Verdict::Swallow => return LRESULT(1),
            Verdict::Leave => {
                tell(News::LeaveBreak);
                return LRESULT(1);
            }
        }
    }
    unsafe { CallNextHookEx(None, code, w, l) }
}

#[cfg(test)]
mod tests {
    use super::{judge, Verdict::*};

    #[test]
    fn a_break_keeps_the_keyboard() {
        const TAB: u16 = 0x09;
        for ours in [false, true] {
            // Alt+Tab, Alt+F4, Win, Win+D, Ctrl+Esc, Alt+Esc, and typing.
            for (key, with) in [(TAB, true), (0x73, true), (0x5B, false), (0x44, true), (0x1B, true), (0x41, false)] {
                assert_eq!(judge(key, true, with, ours), Swallow, "{key:#x}");
                assert_eq!(judge(key, false, with, ours), Pass, "{key:#x} comes up");
            }
            assert_eq!(judge(0x1B, true, false, ours), Leave, "Esc always works");
            for key in [0x10, 0xA2, 0xA4, 0xAD, 0xAE, 0xAF] {
                assert_eq!(judge(key, true, false, ours), Pass);
            }
            for key in [TAB, 0x0D, 0x20] {
                assert_eq!(judge(key, true, false, ours), if ours { Pass } else { Swallow }, "{key:#x}");
            }
        }
    }
}
