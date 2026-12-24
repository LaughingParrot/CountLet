//! What the installer asks of CountLet: to end every copy, and to take back what it set up in Windows.

use super::{hub, link, program, startup};
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{LPARAM, WPARAM},
        UI::WindowsAndMessaging::{FindWindowExW, PostMessageW, WM_CLOSE},
    },
};

/// CountLet saves within this time, also on a slow disk.
const PATIENCE: Duration = Duration::from_secs(6);
/// A copy whose window is gone may still be saving.
const LAST_WRITE: Duration = Duration::from_secs(2);

/// Asks every window of this kind to close. True if there was one.
fn close(class: PCWSTR) -> bool {
    let mut last = None;
    while let Ok(w) = unsafe { FindWindowExW(None, last, class, None) } {
        let _ = unsafe { PostMessageW(Some(w), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        last = Some(w);
    }
    last.is_some()
}

/// Ends all other copies, so that the program file can be replaced or deleted.
/// `browser` is the folder where browsers find CountLet.
pub fn end_others(browser: &Path) {
    // Otherwise a browser would start the link again at once.
    let _ = link::register(browser, false);
    let Ok(me) = std::env::current_exe() else { return };
    let start = Instant::now();
    let mut closed: Option<Instant> = None;
    loop {
        let open = close(hub::CLASS) | close(link::CLASS);
        let mine = program::others_of(&me);
        if !open && mine.is_empty() {
            return;
        }
        closed = if open { None } else { closed.or_else(|| Some(Instant::now())) };
        // Those that talk to an AI app have no window, so nothing else ends them.
        if start.elapsed() > PATIENCE || closed.is_some_and(|t| t.elapsed() > LAST_WRITE) {
            mine.iter().for_each(|p| p.stop());
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Before CountLet is removed. What the user made or recorded stays.
pub fn clean_up(browser: &Path) {
    end_others(browser);
    if startup::is_entered() {
        let _ = startup::set(false);
    }
    for folder in ["Extension", "Firefox extension"] {
        let _ = fs::remove_dir_all(browser.join(folder));
    }
    // Only if nothing else is in it.
    let _ = fs::remove_dir(browser);
}
