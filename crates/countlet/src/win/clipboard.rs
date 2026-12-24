//! Copying text.

use std::os::windows::ffi::OsStrExt;
use windows::Win32::{
    Foundation::{GlobalFree, HANDLE, HWND},
    System::{
        DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData},
        Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE},
        Ole::CF_UNICODETEXT,
    },
};

/// False if another program keeps the clipboard to itself.
pub fn copy(owner: HWND, text: &str) -> bool {
    pretend!(|d| !d.clipboard_busy.get() && {
        d.clipboard.replace(Some(text.into()));
        true
    });
    let wide: Vec<u16> = std::ffi::OsStr::new(text).encode_wide().chain([0]).collect();
    unsafe {
        // Clipboard history and similar programs hold it for a moment after each change.
        let opened = (0..10).any(|i| {
            if i > 0 {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            OpenClipboard(Some(owner)).is_ok()
        });
        if !opened {
            return false;
        }
        let done = (|| {
            EmptyClipboard().ok()?;
            let memory = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2).ok()?;
            let place = GlobalLock(memory) as *mut u16;
            if !place.is_null() {
                place.copy_from_nonoverlapping(wide.as_ptr(), wide.len());
                let _ = GlobalUnlock(memory);
                // From now on the memory belongs to Windows.
                if SetClipboardData(CF_UNICODETEXT.0.into(), Some(HANDLE(memory.0))).is_ok() {
                    return Some(());
                }
            }
            let _ = GlobalFree(Some(memory));
            None
        })();
        let _ = CloseClipboard();
        done.is_some()
    }
}
