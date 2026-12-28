//! Which windows there are, and which of them have a bar that TickLet can sit in.

use super::{
    program::{behind, class, owner, Seen},
    screens::{scale_at, screen_at},
    theme,
    window::{above_contents, bounds, frame},
};
use countlet_core::{geometry::Rect, settings::Theme};
use windows::{
    core::{w, BOOL, PCWSTR},
    Win32::{
        Foundation::{HWND, LPARAM, RECT},
        Graphics::Dwm::*,
        UI::WindowsAndMessaging::*,
    },
};

/// Narrower windows are dialogs and tools.
const LEAST_WIDTH: f32 = 360.0;
/// With less than this above its contents, a window draws its title bar itself.
const LEAST_TITLE: i32 = 16;

// ---- Which windows ----

fn class_is(window: HWND, names: &[&str]) -> bool {
    names.contains(&class(window).as_str())
}

pub fn is_taskbar(window: HWND) -> bool {
    pretend!(|d| window == d.bar);
    class_is(window, &["Shell_TrayWnd", "Shell_SecondaryTrayWnd"])
}

/// The taskbars of all screens, the main one first.
pub fn taskbars() -> Vec<HWND> {
    pretend!(|d| d.taskbar.borrow().iter().map(|_| d.bar).collect());
    let mut found = Vec::new();
    for name in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
        let mut after = None;
        while let Ok(h) = unsafe { FindWindowExW(None, after, name, PCWSTR::null()) } {
            // Another program could use this name too, and some do.
            if unsafe { IsWindowVisible(h) }.as_bool() && found.len() < 16 {
                found.push(h);
            }
            after = Some(h);
        }
    }
    found
}

fn style(window: HWND, which: WINDOW_LONG_PTR_INDEX) -> u32 {
    unsafe { GetWindowLongPtrW(window, which) as u32 }
}

pub fn is_cloaked(window: HWND) -> bool {
    let mut cloaked = 0u32;
    let size = size_of_val(&cloaked) as u32;
    let _ = unsafe { DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&raw mut cloaked).cast(), size) };
    cloaked != 0
}

/// Whether light text is needed in the title bar of this window. Windows knows which windows want a dark one. An app that
/// draws its title bar itself may not say so, and then most likely follows the theme of Windows.
pub fn has_dark_title(window: HWND) -> bool {
    pretend!(|d| !d.light_titles.get());
    let mut dark = BOOL::default();
    let size = size_of_val(&dark) as u32;
    let _ = unsafe { DwmGetWindowAttribute(window, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw mut dark).cast(), size) };
    let draws_itself = || frame(window).is_some_and(|f| above_contents(window, f) < LEAST_TITLE);
    dark.as_bool() || draws_itself() && theme::is_dark(Theme::System)
}

/// An ordinary window of another app, large enough to have free space in its title bar.
pub fn is_suitable(window: HWND) -> bool {
    pretend!(|d| d.is_other(window) && d.is_open(window));
    unsafe {
        if !IsWindowVisible(window).as_bool() || IsIconic(window).as_bool() || is_cloaked(window) {
            return false;
        }
        let owned = GetWindow(window, GW_OWNER).is_ok_and(|o| !o.is_invalid());
        let plain = style(window, GWL_EXSTYLE) & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE).0 == 0;
        if style(window, GWL_STYLE) & WS_CAPTION.0 != WS_CAPTION.0 || owned || !plain {
            return false;
        }
    }
    let Some(f) = frame(window) else { return false };
    owner(window).is_some_and(|pid| pid != std::process::id())
        && f.w as f32 >= LEAST_WIDTH * scale_at((f.x + f.w / 2, f.y))
}

/// A window of another program that can be seen. In full screen it may have lost its title bar and still draw one.
pub fn is_open_app(window: HWND) -> bool {
    pretend!(|d| d.is_other(window) && d.is_open(window));
    let seen = unsafe { IsWindowVisible(window).as_bool() && !IsIconic(window).as_bool() } && !is_cloaked(window);
    seen && owner(window).is_some_and(|pid| pid != std::process::id())
}

pub fn is_whole_screen(f: Rect) -> bool {
    screen_at((f.x + f.w / 2, f.y + f.h / 2)).is_some_and(|s| f == s.all)
}

/// All top windows, the front one first.
fn each_window(mut stop_at: impl FnMut(HWND) -> bool) -> Option<HWND> {
    unsafe extern "system" fn each(h: HWND, state: LPARAM) -> BOOL {
        let (check, found) = unsafe { &mut *(state.0 as *mut (&mut dyn FnMut(HWND) -> bool, Option<HWND>)) };
        if check(h) {
            *found = Some(h);
        }
        found.is_none().into()
    }
    let mut state: (&mut dyn FnMut(HWND) -> bool, Option<HWND>) = (&mut stop_at, None);
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut state as isize)) };
    state.1
}

/// The suitable window closest to the front.
pub fn top_window() -> Option<HWND> {
    pretend!(|d| d.front());
    each_window(is_suitable)
}

/// The window the user sees at a point, without CountLet's own, if it is suitable.
pub fn window_at(point: (i32, i32)) -> Option<HWND> {
    pretend!(|d| d.front().filter(|h| d.frame(*h).is_some_and(|f| f.contains(point, 0))));
    each_window(|h| {
        let seen = unsafe { IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() } && !is_cloaked(h);
        let passes = style(h, GWL_EXSTYLE) & WS_EX_TRANSPARENT.0 != 0;
        seen && !passes && owner(h) != Some(std::process::id()) && frame(h).is_some_and(|f| f.contains(point, 0))
    })
    .filter(|h| is_suitable(*h))
}

/// They lay a picture of the screen over everything while the user chooses a part of it.
const FREEZERS: [&str; 13] = [
    "SnippingTool.exe", "ScreenClippingHost.exe", "ScreenSketch.exe", "ShareX.exe", "Lightshot.exe", "Greenshot.exe",
    "flameshot.exe", "Snipaste.exe", "PicPick.exe", "Snagit32.exe", "SnagitCapture.exe",
    "PowerToys.PowerOCR.exe", "PowerToys.ScreenRuler.exe",
];

fn is_freezer(exe: &str) -> bool {
    FREEZERS.iter().any(|f| f.eq_ignore_ascii_case(exe))
}

/// A screenshot tool shows this window.
pub(super) fn is_frozen_by(window: HWND) -> bool {
    matches!(behind(window), Seen::App(p) if is_freezer(&p.exe))
}

/// Windows itself or a screenshot tool covers the screen for a moment. That is no app that somebody watches or plays.
fn is_passing(window: HWND) -> bool {
    match behind(window) {
        Seen::App(p) => is_freezer(&p.exe),
        Seen::Shell => true,
        Seen::Nothing => false,
    }
}

/// The full-screen app on this screen, such as a video, a game or a presentation.
/// A maximised window is not one, even when the taskbar hides by itself.
pub fn fills(screen: Rect) -> Option<HWND> {
    pretend!(|d| d.fills(screen));
    let middle = (screen.x + screen.w / 2, screen.y + screen.h / 2);
    let whole = |f: Rect| f.x <= screen.x && f.y <= screen.y && f.x + f.w >= screen.x + screen.w && f.y + f.h >= screen.y + screen.h;
    let top = each_window(|h| {
        let seen = unsafe { IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() };
        // Overlays of other tools lie above everything, too.
        let overlay = style(h, GWL_EXSTYLE) & (WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW).0 != 0;
        let ours = owner(h) == Some(std::process::id());
        let here = || frame(h).filter(|f| f.contains(middle, 0));
        seen && !overlay && !ours && !is_cloaked(h) && here().is_some_and(|f| is_desktop(h) || !whole(f) || !is_passing(h))
    })?;
    let titled = style(top, GWL_STYLE) & WS_CAPTION.0 == WS_CAPTION.0 && unsafe { IsZoomed(top) }.as_bool();
    (frame(top).is_some_and(whole) && !titled && !is_desktop(top)).then_some(top)
}

fn is_desktop(window: HWND) -> bool {
    class_is(window, &["Progman", "WorkerW"])
}

/// Distance from the top of the window to the first row that is on the screen. A maximised window reaches past it.
pub fn hidden_rows(f: Rect) -> i32 {
    screen_at((f.x + f.w / 2, f.y + f.h / 2)).map_or(0, |s| (s.all.y - f.y).max(0))
}

/// Where Windows says that the window buttons are, from the corner of the frame.
pub fn buttons(window: HWND) -> Option<Rect> {
    let (whole, f) = (bounds(window)?, frame(window)?);
    let mut r = RECT::default();
    let size = size_of_val(&r) as u32;
    unsafe { DwmGetWindowAttribute(window, DWMWA_CAPTION_BUTTON_BOUNDS, (&raw mut r).cast(), size) }.ok()?;
    (r.right > r.left).then(|| Rect::new(r.left - (f.x - whole.x), r.top, r.right - r.left, r.bottom - r.top))
}

/// Where the windows of all apps are that can be seen, without what is in them.
pub fn open_frames() -> Vec<Rect> {
    pretend!(|d| d.front().and_then(|h| d.frame(h)).into_iter().collect());
    let mut all = Vec::new();
    each_window(|h| {
        let tool = style(h, GWL_EXSTYLE) & (WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT).0 != 0;
        if !tool && !is_desktop(h) && is_open_app(h) {
            all.extend(frame(h));
        }
        false
    });
    all
}

/// A number that changes when a window is opened or closed, and with it the taskbar.
pub fn sum_of_windows() -> u64 {
    let mut sum = 0xCBF2_9CE4_8422_2325_u64;
    each_window(|h| {
        if unsafe { IsWindowVisible(h) }.as_bool() && !is_cloaked(h) {
            sum = sum.wrapping_add((h.0 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(17));
        }
        false
    });
    sum
}

/// Whether the taskbar at this place is hidden, or just sliding away.
pub fn is_tucked(f: Rect) -> bool {
    screen_at((f.x + f.w / 2, f.y)).is_some_and(|s| f.y + f.h / 2 >= s.all.y + s.all.h || f.y + f.h / 2 <= s.all.y)
}

/// Whether `own` hides behind `other`.
pub fn is_behind(own: HWND, other: HWND) -> bool {
    let first = each_window(|h| h == own || h == other);
    first == Some(other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screenshot_tools_are_no_films() {
        assert!(is_freezer("snippingtool.exe") && !is_freezer("vlc.exe"));
    }

    #[test]
    fn windows_without_a_title_bar_are_left_alone() {
        let desktop = unsafe { GetDesktopWindow() };
        assert!(!is_suitable(desktop) && !is_suitable(HWND::default()));
        for t in taskbars() {
            assert!(is_taskbar(t) && !is_suitable(t));
        }
        assert_eq!(buttons(HWND::default()), None);
    }
}
