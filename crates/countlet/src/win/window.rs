//! Window behaviour that Slint does not offer: no focus, clicks beside the shape, screen areas.

use super::hub::{tell, News};
use countlet_core::geometry::Rect;
use slint::winit_030::{
    winit::{
        platform::windows::{CornerPreference, WindowAttributesExtWindows},
        raw_window_handle::{HasWindowHandle, RawWindowHandle},
        window::WindowAttributes,
    },
    WinitWindowAccessor,
};
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use windows::{
    core::{w, HSTRING},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::{Dwm::*, Gdi::*},
        System::{
            Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ},
            SystemInformation::GetSystemWindowsDirectoryW,
            Threading::GetCurrentThreadId,
        },
        UI::{
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            Input::{KeyboardAndMouse::*, *},
            Shell::{DefSubclassProc, SetWindowSubclass, ShellExecuteW},
            WindowsAndMessaging::*,
        },
    },
};

#[derive(Clone, Copy, PartialEq)]
#[repr(u8)]
enum Kind {
    Normal,
    Quiet,
    Panel,
}

static KIND: AtomicU8 = AtomicU8::new(Kind::Normal as u8);

fn create_as<T>(kind: Kind, create: impl FnOnce() -> T) -> T {
    KIND.store(kind as u8, Relaxed);
    let made = create();
    KIND.store(Kind::Normal as u8, Relaxed);
    made
}

/// Creates a window that will not take focus when it appears.
pub fn quietly<T>(create: impl FnOnce() -> T) -> T {
    create_as(Kind::Quiet, create)
}

/// Creates a window that takes focus but has no taskbar button.
pub fn as_panel<T>(create: impl FnOnce() -> T) -> T {
    create_as(Kind::Panel, create)
}

/// Slint calls this for every new window.
pub fn attributes(a: WindowAttributes) -> WindowAttributes {
    let kind = KIND.load(Relaxed);
    if kind == Kind::Quiet as u8 {
        return a.with_active(false).with_skip_taskbar(true);
    }
    a.with_skip_taskbar(kind == Kind::Panel as u8)
        .with_undecorated_shadow(true)
        .with_corner_preference(CornerPreference::Round)
}

/// `None` until Slint has really created the window.
pub fn handle(w: &slint::Window) -> Option<HWND> {
    pretend!(|d| Some(d.own()));
    w.with_winit_window(|w| match w.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(HWND(h.hwnd.get() as *mut _)),
        _ => None,
    })?
}

/// Windows draws parts of a title bar over a borderless window when it is clicked. This stops it.
unsafe extern "system" fn no_frame(h: HWND, msg: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    const DRAW_CAPTION: u32 = 0xAE;
    const DRAW_FRAME: u32 = 0xAF;
    match msg {
        WM_NCACTIVATE => LRESULT(1),
        WM_NCPAINT | DRAW_CAPTION | DRAW_FRAME => LRESULT(0),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => unsafe { DefSubclassProc(h, msg, w, l) },
    }
}

/// Slint can only answer a right click on the tray icon with a plain menu of Windows. This takes over the right click
/// and returns whether that worked; otherwise the plain menu stays. It also hears when the mouse points at the icon.
pub fn watch_tray() -> bool {
    const FROM_ICON: u32 = WM_APP + 1;
    thread_local!(static TOLD: std::cell::Cell<u64> = const { std::cell::Cell::new(0) });
    unsafe extern "system" fn on_tray(h: HWND, msg: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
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
    unsafe extern "system" fn find(h: HWND, found: LPARAM) -> windows::core::BOOL {
        let mut name = [0; 32];
        let n = unsafe { GetClassNameW(h, &mut name) } as usize;
        if String::from_utf16_lossy(&name[..n]) == "SlintSystemTrayWindow" {
            unsafe { *(found.0 as *mut Option<HWND>) = Some(h) };
        }
        true.into()
    }
    let mut tray: Option<HWND> = None;
    unsafe {
        let _ = EnumThreadWindows(GetCurrentThreadId(), Some(find), LPARAM(&raw mut tray as isize));
        tray.is_some_and(|h| SetWindowSubclass(h, Some(on_tray), 3, 0).as_bool())
    }
}

/// Display scale of the screen that holds a point.
pub fn scale_at((x, y): (i32, i32)) -> f32 {
    pretend!(|d| d.scale_at((x, y)));
    let (mut dx, mut dy) = (96, 96);
    let _ = unsafe {
        let screen = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        GetDpiForMonitor(screen, MDT_EFFECTIVE_DPI, &mut dx, &mut dy)
    };
    dx as f32 / 96.0
}

/// Never takes focus and never shows in Alt+Tab or the taskbar.
pub fn make_floating(h: HWND, ignore_mouse: bool) {
    unsafe {
        let mut ex = WINDOW_EX_STYLE(GetWindowLongPtrW(h, GWL_EXSTYLE) as u32);
        ex |= WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
        ex &= !WS_EX_APPWINDOW;
        if ignore_mouse {
            ex |= WS_EX_TRANSPARENT | WS_EX_LAYERED;
        }
        SetWindowLongPtrW(h, GWL_EXSTYLE, ex.0 as isize);
        let _ = SetWindowSubclass(h, Some(no_frame), 1, 0);
        if ignore_mouse {
            let _ = SetLayeredWindowAttributes(h, Default::default(), 255, LWA_ALPHA);
        }
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED;
        let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
    }
}

pub fn move_to(h: HWND, x: i32, y: i32) {
    unsafe {
        let _ = SetWindowPos(h, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER);
    }
}

/// Puts one floating window right below another one.
pub fn put_below(h: HWND, above: HWND) {
    unsafe {
        let _ = SetWindowPos(h, Some(above), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

/// Limits the window to these rounded shapes. Clicks anywhere else reach the app below.
pub fn set_outline(h: HWND, shapes: &[(Rect, i32)]) {
    unsafe {
        let all = CreateRectRgn(0, 0, 0, 0);
        for (r, radius) in shapes {
            let one = CreateRoundRectRgn(r.x, r.y, r.x + r.w + 1, r.y + r.h + 1, radius * 2, radius * 2);
            CombineRgn(Some(all), Some(all), Some(one), RGN_OR);
            let _ = DeleteObject(one.into());
        }
        // Windows owns `all` from here on.
        SetWindowRgn(h, Some(all), false);
    }
}

/// The window library asks for every raw mouse and keyboard event. CountLet uses none of them,
/// and they stop the shortcut recorder from working.
pub fn ignore_raw_input() {
    let remove =
        |usage| RAWINPUTDEVICE { usUsagePage: 1, usUsage: usage, dwFlags: RIDEV_REMOVE, hwndTarget: HWND::default() };
    let (mouse, keyboard) = (remove(2), remove(6));
    let _ = unsafe { RegisterRawInputDevices(&[mouse, keyboard], size_of::<RAWINPUTDEVICE>() as u32) };
}

/// Brings a window to the front and gives it the keyboard.
pub fn focus(h: HWND) {
    unsafe {
        if IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        }
        let _ = SetForegroundWindow(h);
    }
}

/// Gives the keyboard to a window also while the user is in another app. Windows allows that only to the program that
/// had the last input, so an empty one comes first. It moves and presses nothing.
pub fn take_keyboard(h: HWND) {
    pretend!(|d| d.keep_front());
    let nothing = INPUT { r#type: INPUT_MOUSE, ..Default::default() };
    unsafe { SendInput(&[nothing], size_of::<INPUT>() as i32) };
    focus(h);
}

/// Returns the keyboard to the app that had it.
pub fn give_back(h: HWND) {
    pretend!(|d| d.return_to(h));
    let _ = unsafe { SetForegroundWindow(h) };
}

/// Whether the window in use belongs to CountLet.
pub fn ours_in_front() -> bool {
    pretend!(|d| d.front().is_none());
    let mut id = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut id)) };
    id == std::process::id()
}

pub fn cursor() -> (i32, i32) {
    pretend!(|d| d.mouse.get());
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

/// Where the mouse was when the message that is handled now was sent.
pub fn cursor_of_message() -> (i32, i32) {
    pretend!(|d| d.mouse.get());
    let both = unsafe { GetMessagePos() };
    (i32::from(both as u16 as i16), i32::from((both >> 16) as u16 as i16))
}

/// Whether Ctrl and Shift are held. No other key is ever read.
pub fn keys() -> (bool, bool) {
    pretend!(|d| d.keys.get());
    let held = |k: VIRTUAL_KEY| unsafe { GetAsyncKeyState(k.0.into()) } < 0;
    (held(VK_CONTROL), held(VK_SHIFT))
}

/// Whether the main mouse button is down right now.
pub fn button_held() -> bool {
    pretend!(|d| d.button.get());
    unsafe {
        let button = if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON };
        // Behind an app with more rights the first answer is always no. What our own messages told is still right
        // then. It is not enough by itself, because a lock screen can swallow the release.
        is_down(
            GetAsyncKeyState(button.0.into()) < 0,
            // Not whether the mouse is captured: Windows can end that before the release.
            || GetKeyState(VK_LBUTTON.0.into()) < 0,
            super::rights::is_shut_out,
        )
    }
}

/// Whether any mouse button is down, wherever the mouse is.
pub fn any_button_held() -> bool {
    pretend!(|d| d.button.get());
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].into_iter().any(|b| unsafe { GetAsyncKeyState(b.0.into()) } < 0)
}

fn is_down(seen: bool, told: impl FnOnce() -> bool, shut_out: impl FnOnce() -> bool) -> bool {
    seen || told() && shut_out()
}

/// Hides a window without closing it: it keeps its place and its contents, and clicks pass through.
pub fn conceal(h: HWND, on: bool) {
    pretend!(|d| d.concealed.set(on && h == d.own()));
    let on = windows::core::BOOL::from(on);
    let _ = unsafe { DwmSetWindowAttribute(h, DWMWA_CLOAK, (&raw const on).cast(), size_of_val(&on) as u32) };
}

/// Whether the user can see this window: it is shown and not minimised.
pub fn is_open(h: HWND) -> bool {
    pretend!(|d| d.is_open(h));
    unsafe { IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() }
}

/// Lets a window lie on that of another app: it takes no focus and is not in Alt+Tab.
pub fn make_cover(h: HWND) {
    unsafe {
        let mut ex = WINDOW_EX_STYLE(GetWindowLongPtrW(h, GWL_EXSTYLE) as u32);
        ex |= WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
        ex &= !(WS_EX_APPWINDOW | WS_EX_TOPMOST);
        SetWindowLongPtrW(h, GWL_EXSTYLE, ex.0 as isize);
        let _ = SetWindowSubclass(h, Some(no_frame), 1, 0);
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED;
        let _ = SetWindowPos(h, None, 0, 0, 0, 0, flags);
    }
}

/// Covers a whole screen, also the taskbar.
pub fn cover_screen(h: HWND, screen: Rect) {
    for _ in 0..2 {
        let _ = unsafe { SetWindowPos(h, Some(HWND_TOPMOST), screen.x, screen.y, screen.w, screen.h, SWP_NOACTIVATE) };
    }
}

/// Puts a window directly above another one, so that what lies above that also lies above this.
pub fn lay_over(h: HWND, under: HWND, r: Rect) {
    unsafe {
        let above = GetWindow(under, GW_HWNDPREV).ok();
        let stays = if above == Some(h) { SWP_NOZORDER } else { SET_WINDOW_POS_FLAGS(0) };
        let above = above.filter(|a| *a != h).unwrap_or(HWND_TOP);
        // On another screen Windows changes the size once more.
        for _ in 0..2 {
            let _ = SetWindowPos(h, Some(above), r.x, r.y, r.w, r.h, SWP_NOACTIVATE | stays);
            if bounds(h) == Some(r) {
                break;
            }
        }
    }
}

/// The height of what Windows draws above the contents of a window with this frame.
pub fn above_contents(h: HWND, frame: Rect) -> i32 {
    let mut p = POINT::default();
    let known = unsafe { ClientToScreen(h, &mut p) }.as_bool();
    if known { p.y - frame.y } else { 0 }
}

/// The window to which a dialog belongs, or the window itself.
pub fn whole_app(h: HWND) -> HWND {
    let root = unsafe { GetAncestor(h, GA_ROOTOWNER) };
    if root.is_invalid() { h } else { root }
}

pub fn is_maximised(h: HWND) -> bool {
    unsafe { IsZoomed(h) }.as_bool()
}

/// The part of a browser window that shows the page. Only browsers related to Chrome tell it.
pub fn page_of(browser: HWND) -> Option<Rect> {
    unsafe extern "system" fn look(h: HWND, out: LPARAM) -> windows::core::BOOL {
        let mut name = [0; 40];
        let n = unsafe { GetClassNameW(h, &mut name) } as usize;
        if String::from_utf16_lossy(&name[..n]) == "Chrome_RenderWidgetHostHWND" && unsafe { IsWindowVisible(h) }.as_bool() {
            let best = unsafe { &mut *(out.0 as *mut Option<Rect>) };
            let size = |r: Rect| i64::from(r.w) * i64::from(r.h);
            // The others are panels at the side.
            *best = bounds(h).into_iter().chain(*best).max_by_key(|r| size(*r));
        }
        true.into()
    }
    let mut best: Option<Rect> = None;
    let _ = unsafe { EnumChildWindows(Some(browser), Some(look), LPARAM(&raw mut best as isize)) };
    best
}

/// Asks a window to close, as its own button does. False if it cannot be asked now.
pub fn ask_to_close(h: HWND) -> bool {
    pretend!(|d| d.close_app(h));
    // It is disabled while one of its dialogs waits for an answer.
    unsafe { IsWindowEnabled(h).as_bool() && PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok() }
}

/// Also false for a window that is closed.
pub fn is_minimised(window: isize) -> bool {
    pretend!(|d| d.is_minimised(HWND(window as _)));
    unsafe { IsIconic(HWND(window as _)) }.as_bool()
}

pub fn bounds(h: HWND) -> Option<Rect> {
    pretend!(|d| d.frame(h));
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r) }.ok()?;
    Some(from_rect(r))
}

/// Whether the window in use is this one.
pub fn in_front(h: HWND) -> bool {
    pretend!(|d| d.front().is_none() && h == d.own());
    unsafe { GetForegroundWindow() == h }
}

/// Tells the user why CountLet stopped. There is no other place to show it.
pub fn report_failure(what: &str, why: &str) {
    let text = HSTRING::from(format!("{what}\n\n{why}"));
    unsafe { MessageBoxW(None, &text, w!("CountLet"), MB_OK | MB_ICONERROR) };
}

/// Shows a folder in File Explorer.
pub fn open_folder(folder: &std::path::Path) {
    pretend!(|d| d.opened.borrow_mut().push(folder.display().to_string()));
    if let Some(explorer) = explorer() {
        let _ = std::process::Command::new(explorer).arg(folder).spawn();
    }
}

/// Opens a file or an address in the app that the user has chosen for it. False if that did not work.
pub fn open(what: &str) -> bool {
    pretend!(|d| {
        d.opened.borrow_mut().push(what.into());
        d.can_open.get()
    });
    let done = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(what), None, None, SW_SHOWNORMAL) };
    // Numbers up to 32 are errors.
    done.0 as isize > 32
}

/// Such as "11, build 26300".
pub fn version() -> String {
    let mut text = [0u16; 32];
    let mut size = size_of_val(&text) as u32;
    let key = w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
    let out = Some(text.as_mut_ptr().cast());
    let read = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key, w!("CurrentBuildNumber"), RRF_RT_REG_SZ, None, out, Some(&mut size)) };
    let end = text.iter().position(|c| *c == 0).filter(|_| read.is_ok()).unwrap_or(0);
    match String::from_utf16_lossy(&text[..end]).parse::<u32>() {
        Ok(build) => format!("{}, build {build}", if build >= 22000 { 11 } else { 10 }),
        Err(_) => "unknown".into(),
    }
}

/// With its whole path. The name alone would also find a file that someone put beside CountLet.
fn explorer() -> Option<std::path::PathBuf> {
    let mut text = [0u16; 260];
    let len = unsafe { GetSystemWindowsDirectoryW(Some(&mut text)) } as usize;
    let folder = text.get(..len).filter(|t| !t.is_empty())?;
    Some(std::path::PathBuf::from(String::from_utf16(folder).ok()?).join("explorer.exe"))
}

/// Display scale of the main screen, which always holds the point (0, 0).
pub fn main_scale() -> f32 {
    scale_at((0, 0))
}

/// One screen: all of it, and its usable area without taskbars.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Screen {
    pub all: Rect,
    pub work: Rect,
    main: bool,
}

impl Screen {
    #[cfg(test)]
    pub fn new(all: Rect, work: Rect, main: bool) -> Screen {
        Screen { all, work, main }
    }
}

fn from_rect(r: RECT) -> Rect {
    Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top)
}

fn screen(m: HMONITOR) -> Option<Screen> {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let known = unsafe { GetMonitorInfoW(m, &mut info) }.as_bool();
    known.then(|| Screen {
        all: from_rect(info.rcMonitor),
        work: from_rect(info.rcWork),
        main: info.dwFlags & 1 != 0,
    })
}

/// The screen that holds a point, or the closest one.
pub fn screen_at((x, y): (i32, i32)) -> Option<Screen> {
    pretend!(|d| d.screen_at((x, y)));
    screen(unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) })
}

/// The main screen comes first.
pub fn screens() -> Vec<Screen> {
    pretend!(|d| d.screens.borrow().clone());
    unsafe extern "system" fn add(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> windows::core::BOOL {
        let out = unsafe { &mut *(out.0 as *mut Vec<Screen>) };
        out.extend(screen(m));
        true.into()
    }
    let mut found: Vec<Screen> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(add), LPARAM(&raw mut found as isize));
    }
    found.sort_by_key(|s| !s.main);
    found
}

/// Usable screen areas without taskbars, the main screen first.
pub fn work_areas() -> Vec<Rect> {
    screens().into_iter().map(|s| s.work).collect()
}

/// The visible frame of a window, without the invisible edges Windows adds for resizing.
pub fn frame(h: HWND) -> Option<Rect> {
    pretend!(|d| d.frame(h));
    let mut r = RECT::default();
    let size = size_of_val(&r) as u32;
    unsafe { DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut r).cast(), size) }.ok()?;
    Some(from_rect(r)).filter(|r| r.w > 0 && r.h > 0)
}

/// The text cursor of the app in front, if it tells where that is.
pub fn caret() -> Option<(i32, i32)> {
    pretend!(|d| {
        let _ = d;
        None
    });
    unsafe {
        let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        GetGUIThreadInfo(0, &mut info).ok()?;
        let r = info.rcCaret;
        let mut p = POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 };
        (!info.hwndCaret.is_invalid() && ClientToScreen(info.hwndCaret, &mut p).as_bool()).then_some((p.x, p.y))
    }
}

/// Windows 11 rounds the corners.
pub fn round_corners(h: HWND) {
    let round = DWMWCP_ROUND;
    let size = size_of_val(&round) as u32;
    let _ = unsafe { DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const round).cast(), size) };
}

pub fn front_window() -> HWND {
    pretend!(|d| d.front().unwrap_or(d.own()));
    unsafe { GetForegroundWindow() }
}

/// Puts a window above all others, the taskbar included, without giving it the keyboard.
pub fn raise(h: HWND) {
    unsafe {
        let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

/// Whether the user wants movement. Windows has a switch for it.
pub fn animations() -> bool {
    pretend!(|d| {
        let _ = d;
        false
    });
    let mut on = windows::core::BOOL::from(true);
    let _ = unsafe {
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), Default::default())
    };
    on.as_bool()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explorer_is_the_one_of_windows() {
        let path = explorer().unwrap();
        assert!(path.is_absolute() && path.is_file(), "{path:?}");
        assert_eq!(path.parent().unwrap().as_os_str().to_ascii_lowercase(), std::env::var_os("SystemRoot").unwrap().to_ascii_lowercase());
    }

    #[test]
    fn a_button_is_still_held_when_windows_hides_it_behind_task_manager() {
        assert!(is_down(true, || false, || false));
        assert!(is_down(false, || true, || true), "an app with more rights is in front");
        assert!(!is_down(false, || true, || false), "the release was lost");
        assert!(!is_down(false, || false, || true), "released");
    }

    #[test]
    fn the_main_screen_comes_first() {
        let areas = work_areas();
        assert!(areas.iter().all(|a| a.w > 0 && a.h > 0));
        // The main screen holds (0, 0); a taskbar at the top or left can push its free area a little.
        assert!(areas[0].contains((0, 0), 200), "{areas:?}");
        assert!((1.0..=5.0).contains(&main_scale()));
    }
}
