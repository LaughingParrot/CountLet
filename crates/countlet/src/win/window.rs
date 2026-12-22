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
        System::Threading::GetCurrentThreadId,
        UI::{
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            Input::{KeyboardAndMouse::*, *},
            Shell::{DefSubclassProc, SetWindowSubclass},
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
/// and returns whether that worked; otherwise the plain menu stays.
pub fn watch_tray() -> bool {
    const FROM_ICON: u32 = WM_APP + 1;
    unsafe extern "system" fn on_tray(h: HWND, msg: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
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

/// The window library asks for every raw mouse and keyboard event. Countlet uses none of them,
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

/// Whether the window in use belongs to Countlet.
pub fn ours_in_front() -> bool {
    let mut id = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut id)) };
    id == std::process::id()
}

pub fn cursor() -> (i32, i32) {
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

/// Whether Ctrl and Shift are held. No other key is ever read.
pub fn keys() -> (bool, bool) {
    let held = |k: VIRTUAL_KEY| unsafe { GetAsyncKeyState(k.0.into()) } < 0;
    (held(VK_CONTROL), held(VK_SHIFT))
}

/// Whether the main mouse button is down right now.
pub fn button_held() -> bool {
    unsafe {
        let button = if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON };
        GetAsyncKeyState(button.0.into()) < 0
    }
}

/// Hides a window without closing it: it keeps its place and its contents, and clicks pass through.
pub fn conceal(h: HWND, on: bool) {
    let on = windows::core::BOOL::from(on);
    let _ = unsafe { DwmSetWindowAttribute(h, DWMWA_CLOAK, (&raw const on).cast(), size_of_val(&on) as u32) };
}

/// Whether the user can see this window: it is shown and not minimised.
pub fn is_open(h: HWND) -> bool {
    unsafe { IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() }
}

pub fn bounds(h: HWND) -> Option<Rect> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r) }.ok()?;
    Some(Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top))
}

/// Whether the window in use is this one.
pub fn in_front(h: HWND) -> bool {
    unsafe { GetForegroundWindow() == h }
}

/// Tells the user why Countlet stopped. There is no other place to show it.
pub fn report_failure(what: &str, why: &str) {
    let text = HSTRING::from(format!("{what}\n\n{why}"));
    unsafe { MessageBoxW(None, &text, w!("Countlet"), MB_OK | MB_ICONERROR) };
}

/// Display scale of the main screen, which always holds the point (0, 0).
pub fn main_scale() -> f32 {
    scale_at((0, 0))
}

/// Usable screen areas without taskbars, the main screen first.
pub fn work_areas() -> Vec<Rect> {
    unsafe extern "system" fn add(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> windows::core::BOOL {
        let out = unsafe { &mut *(out.0 as *mut Vec<(bool, Rect)>) };
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if unsafe { GetMonitorInfoW(m, &mut info) }.as_bool() {
            let r = info.rcWork;
            out.push((info.dwFlags & 1 != 0, Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top)));
        }
        true.into()
    }
    let mut found: Vec<(bool, Rect)> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(add), LPARAM(&raw mut found as isize));
    }
    found.sort_by_key(|(main, _)| !main);
    found.into_iter().map(|(_, r)| r).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_main_screen_comes_first() {
        let areas = work_areas();
        assert!(areas.iter().all(|a| a.w > 0 && a.h > 0));
        // The main screen holds (0, 0); a taskbar at the top or left can push its free area a little.
        assert!(areas[0].contains((0, 0), 200), "{areas:?}");
        assert!((1.0..=5.0).contains(&main_scale()));
    }
}
