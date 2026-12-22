//! Only one Countlet runs at a time.

use super::hub;
use windows::{
    core::w,
    Win32::{
        Foundation::{GetLastError, ERROR_ALREADY_EXISTS, LPARAM, WPARAM},
        System::Threading::CreateMutexW,
        UI::WindowsAndMessaging::{AllowSetForegroundWindow, FindWindowW, PostMessageW, ASFW_ANY},
    },
};

/// False when Countlet is already running; that copy is told, so it can show itself.
pub fn claim() -> bool {
    unsafe {
        // Windows frees it when the program ends, so the handle is left open on purpose.
        let made = CreateMutexW(None, false, w!("Local\\Countlet.OnlyOne"));
        if made.is_err() || GetLastError() != ERROR_ALREADY_EXISTS {
            return true;
        }
        if let Ok(other) = FindWindowW(hub::CLASS, None) {
            // Lets that copy bring its settings window to the front.
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            let _ = PostMessageW(Some(other), hub::OPENED_AGAIN, WPARAM(0), LPARAM(0));
        }
        false
    }
}
