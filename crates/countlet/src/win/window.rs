//! Window behaviour that Slint does not offer: no focus, clicks beside the shape, screen areas.

use countlet_core::geometry::Rect;
use slint::winit_030::{
    winit::{
        platform::windows::WindowAttributesExtWindows,
        raw_window_handle::{HasWindowHandle, RawWindowHandle},
        window::WindowAttributes,
    },
    WinitWindowAccessor,
};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::*,
    UI::{
        Input::KeyboardAndMouse::*,
        Shell::{DefSubclassProc, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

static QUIET: AtomicBool = AtomicBool::new(false);

/// Creates a window that will not take focus when it appears.
pub fn quietly<T>(create: impl FnOnce() -> T) -> T {
    QUIET.store(true, Relaxed);
    let made = create();
    QUIET.store(false, Relaxed);
    made
}

/// Slint calls this for every new window.
pub fn attributes(a: WindowAttributes) -> WindowAttributes {
    if QUIET.load(Relaxed) {
        a.with_active(false).with_skip_taskbar(true)
    } else {
        a
    }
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

/// Draws now instead of at the next turn, so a move and a redraw appear together.
pub fn draw_now(h: HWND) {
    unsafe {
        let _ = RedrawWindow(Some(h), None, None, RDW_INVALIDATE | RDW_UPDATENOW);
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
