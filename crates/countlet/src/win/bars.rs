//! Which windows there are, and which of them have a bar that TickLet can sit in.

use super::{
    program::{behind, class, owner, Seen},
    screens::screen_at,
    theme,
    window::{above_contents, bounds, frame},
};
use countlet_core::{geometry::{overlap, Rect}, settings::Theme};
use windows::{
    core::{w, BOOL, PCWSTR},
    Win32::{
        Foundation::{HWND, LPARAM, RECT},
        Graphics::{
            Dwm::*,
            Gdi::{GetWindowRgnBox, NULLREGION, RGN_ERROR},
        },
        UI::WindowsAndMessaging::*,
    },
};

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

/// Where a window can be seen. Some tools have a large window of which Windows shows only a small shape, such as a bar of
/// buttons. The rest of it covers nothing.
fn seen_part(window: HWND) -> Option<Rect> {
    let f = frame(window)?;
    let mut r = RECT::default();
    match unsafe { GetWindowRgnBox(window, &mut r) } {
        // It has no shape.
        RGN_ERROR => Some(f),
        NULLREGION => None,
        _ => bounds(window).map(|b| Rect::new(b.x + r.left, b.y + r.top, r.right - r.left, r.bottom - r.top)),
    }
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

/// A window of its own of another app, however small. One that belongs to another window, such as Save, is none.
pub fn is_app(window: HWND) -> bool {
    pretend!(|d| d.is_open(window) && !matches!(d.kind(window), None | Some(super::pretend::Kind::Dialog)));
    let owned = unsafe { GetWindow(window, GW_OWNER) }.is_ok_and(|o| !o.is_invalid());
    let plain = style(window, GWL_EXSTYLE) & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE).0 == 0;
    is_open_app(window) && !owned && plain && frame(window).is_some() && !is_desktop(window) && !is_taskbar(window)
}

/// The user works in this app now. A screenshot tool or Windows itself is only there for a moment.
pub fn is_in_use(window: HWND) -> bool {
    pretend!(|d| is_app(window) && d.kind(window) != Some(super::pretend::Kind::Passing));
    is_app(window) && !is_passing(window)
}

/// The same with a title bar that TickLet could sit in.
pub fn is_suitable(window: HWND) -> bool {
    pretend!(|d| d.is_open(window) && d.kind(window) == Some(super::pretend::Kind::Titled));
    style(window, GWL_STYLE) & WS_CAPTION.0 == WS_CAPTION.0 && is_app(window)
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
    pretend!(|d| d.in_order().into_iter().find(|h| is_suitable(*h)));
    each_window(is_suitable)
}

/// What menus, hints and the like are made of. They are gone again in a moment.
fn is_brief(window: HWND, app: Option<u32>) -> bool {
    let tool = style(window, GWL_EXSTYLE) & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE).0 != 0;
    let titled = style(window, GWL_STYLE) & WS_CAPTION.0 == WS_CAPTION.0;
    class_is(window, &["#32768", "tooltips_class32"]) || owner(window) == app && (tool || !titled)
}

/// The windows that lie over this part of another one, the front one first. Of CountLet's own only the settings count.
pub fn above(window: HWND, part: Rect, settings: Option<HWND>) -> Vec<(HWND, Rect)> {
    pretend!(|d| d.above(window, part, settings));
    let (app, own) = (owner(window), Some(std::process::id()));
    let mut all = Vec::new();
    each_window(|h| {
        if h == window {
            return true;
        }
        let ex = style(h, GWL_EXSTYLE);
        let seen = unsafe { IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() };
        if !seen || ex & WS_EX_TRANSPARENT.0 != 0 || owner(h) == own && Some(h) != settings {
            return false;
        }
        let Some(f) = seen_part(h).filter(|f| overlap(*f, part)) else { return false };
        // Some tools lay an empty window over the whole screen.
        let empty = ex & (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW).0 != 0 && is_whole_screen(f);
        if is_cloaked(h) || empty || Some(h) != settings && (is_brief(h, app) || is_desktop(h) || is_passing(h)) {
            return false;
        }
        all.push((h, f));
        false
    });
    all
}

/// The app that is on top on this screen. It may have no title bar.
pub fn top_on(screen: Rect) -> Option<HWND> {
    let here = |f: Rect| screen.contains((f.x + f.w / 2, f.y + f.h / 2), 0);
    pretend!(|d| d.in_order().into_iter().find(|h| is_app(*h) && d.frame(*h).is_some_and(here)));
    each_window(|h| is_app(h) && frame(h).is_some_and(here) && !is_passing(h))
}

/// Whether the user sees this window of CountLet at a point. TickLet and its messages do not count.
pub fn is_seen_at(window: HWND, point: (i32, i32)) -> bool {
    let spot = Rect::new(point.0, point.1, 1, 1);
    frame(window).is_some_and(|f| f.contains(point, 0)) && above(window, spot, Some(window)).is_empty()
}

/// Whether the taskbar can be seen although this window fills the screen.
pub fn taskbar_is_above(taskbar: HWND, window: HWND) -> bool {
    pretend!(|d| d.taskbar_above.get() && taskbar == d.bar && window != d.bar);
    is_behind(window, taskbar)
}

/// Whether this window belongs to the app with this key, or with this file name.
pub fn is_of(window: HWND, key: &str) -> bool {
    pretend!(|d| d.is_other(window) && key.starts_with(super::pretend::EDITOR));
    matches!(behind(window), Seen::App(p) if if key.contains('#') { p.key() == key } else { p.exe.eq_ignore_ascii_case(key) })
}

/// The open window of that app that was used last.
pub fn window_of(key: &str) -> Option<HWND> {
    pretend!(|d| d.in_order().into_iter().find(|h| is_suitable(*h) && is_of(*h, key)));
    each_window(|h| is_suitable(h) && is_of(h, key))
}

/// A game may not be asked anything while it runs.
pub fn is_game(window: HWND) -> bool {
    pretend!(|d| d.in_game.get());
    matches!(behind(window), Seen::App(p) if p.is_game())
}

/// The window the user sees at a point, without CountLet's own, if it is suitable.
pub fn window_at(point: (i32, i32)) -> Option<HWND> {
    pretend!(|d| d.in_order().into_iter().find(|h| d.frame(*h).is_some_and(|f| f.contains(point, 0))).filter(|h| is_suitable(*h)));
    each_window(|h| {
        let seen = unsafe { IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() } && !is_cloaked(h);
        let passes = style(h, GWL_EXSTYLE) & WS_EX_TRANSPARENT.0 != 0;
        seen && !passes && owner(h) != Some(std::process::id()) && seen_part(h).is_some_and(|f| f.contains(point, 0))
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
        let here = || seen_part(h).filter(|f| f.contains(middle, 0));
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
    fn a_window_that_is_cut_to_a_shape_covers_only_that() {
        use windows::Win32::{
            Graphics::Gdi::{CreateRectRgn, SetWindowRgn},
            UI::HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
        };
        unsafe {
            // CountLet counts in real pixels, too.
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            // It is never shown.
            let h = CreateWindowExW(WS_EX_NOACTIVATE, w!("STATIC"), w!(""), WS_POPUP, 0, -10, 1900, 300, None, None, None, None).unwrap();
            assert_eq!(seen_part(h), Some(Rect::new(0, -10, 1900, 300)), "without a shape it is all there");
            assert_ne!(SetWindowRgn(h, Some(CreateRectRgn(700, 20, 1200, 80)), false), 0);
            assert_eq!(seen_part(h), Some(Rect::new(700, 10, 500, 60)));
            assert_ne!(SetWindowRgn(h, Some(CreateRectRgn(0, 0, 0, 0)), false), 0);
            assert_eq!(seen_part(h), None, "nothing of it is left");
            assert_ne!(SetWindowRgn(h, None, false), 0);
            assert_eq!(seen_part(h), Some(Rect::new(0, -10, 1900, 300)));
            let _ = DestroyWindow(h);
        }
        assert_eq!(seen_part(HWND::default()), None);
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
