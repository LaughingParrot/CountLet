//! Window behaviour that Slint does not offer: no focus, clicks beside the shape, one window above another.

use super::screens::from_rect;
use countlet_core::geometry::Rect;
use slint::winit_030::{
    winit::{
        platform::windows::{CornerPreference, WindowAttributesExtWindows},
        raw_window_handle::{HasWindowHandle, RawWindowHandle},
        window::WindowAttributes,
    },
    WinitWindowAccessor,
};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};
use windows::{
    core::{s, w},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::{Dwm::*, Gdi::*},
        System::{
            LibraryLoader::{GetModuleHandleW, GetProcAddress},
            Threading::GetCurrentThreadId,
        },
        UI::{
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

/// Whether screenshots, recordings and shared screens go without the windows of CountLet.
static HIDDEN: AtomicBool = AtomicBool::new(false);

/// For all windows, those that are open and those that come. Windows itself draws notifications and the tray icon.
pub fn hide_in_captures(on: bool) {
    unsafe extern "system" fn change(h: HWND, _: LPARAM) -> windows::core::BOOL {
        mark(h);
        true.into()
    }
    pretend!(|d| d.hidden.set(on));
    if HIDDEN.swap(on, Relaxed) == on {
        return;
    }
    unsafe {
        let _ = EnumThreadWindows(GetCurrentThreadId(), Some(change), LPARAM(0));
    }
}

/// Tells Windows whether captures may show this window.
fn mark(h: HWND) {
    let how = if HIDDEN.load(Relaxed) { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
    let _ = unsafe { SetWindowDisplayAffinity(h, how) };
}

/// Slint calls this for every new window.
pub fn attributes(a: WindowAttributes) -> WindowAttributes {
    let a = a.with_content_protected(HIDDEN.load(Relaxed));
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
    mark(h);
}

pub fn move_to(h: HWND, x: i32, y: i32) {
    unsafe {
        let _ = SetWindowPos(h, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER);
    }
}

/// Moves a window and gives it this size, in one step.
pub fn put(h: HWND, r: Rect) {
    pretend!(also |d| d.put_at.set(r));
    unsafe {
        let _ = SetWindowPos(h, None, r.x, r.y, r.w, r.h, SWP_NOACTIVATE | SWP_NOZORDER);
    }
}

/// Makes a floating window part of the taskbar, or of nothing. While Start or Search is open, Windows lifts the taskbar
/// above every ordinary window, however high that is, and only what belonged to the taskbar before goes with it. If
/// Explorer ends, the window stays and belongs to nothing.
/// False while the taskbar is lifted: a window that leaves it then would never come down again.
pub fn belong_to(h: HWND, taskbar: Option<HWND>) -> bool {
    pretend!(|d| {
        let free = !d.taskbar_lifted.get();
        if free {
            d.in_taskbar.set(taskbar == Some(d.bar));
        }
        free
    });
    let new = taskbar.unwrap_or_default();
    // `GetWindow` finds no owner while the taskbar is lifted.
    let old = HWND(unsafe { GetWindowLongPtrW(h, GWLP_HWNDPARENT) } as *mut _);
    if old == new {
        return true;
    }
    let free = !is_lifted(old) && !is_lifted(new);
    if free {
        unsafe { SetWindowLongPtrW(h, GWLP_HWNDPARENT, new.0 as isize) };
        // No way is known in which it gets lost, but nobody would notice before the picture is shared.
        mark(h);
    }
    free
}

/// Whether Windows holds this window above all ordinary ones. Only an undocumented function tells it, so without that
/// function no window counts as lifted.
fn is_lifted(h: HWND) -> bool {
    type GetWindowBand = unsafe extern "system" fn(HWND, *mut u32) -> windows::core::BOOL;
    static ASK: std::sync::OnceLock<Option<GetWindowBand>> = std::sync::OnceLock::new();
    const ORDINARY: u32 = 1;
    let ask = ASK.get_or_init(|| unsafe {
        let found = GetProcAddress(GetModuleHandleW(w!("user32.dll")).ok()?, s!("GetWindowBand"))?;
        Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, GetWindowBand>(found))
    });
    let mut band = ORDINARY;
    let known = ask.is_some_and(|ask| !h.is_invalid() && unsafe { ask(h, &mut band) }.as_bool());
    known && band != ORDINARY
}

/// Puts one floating window right below another one.
pub fn put_below(h: HWND, above: HWND) {
    unsafe {
        let _ = SetWindowPos(h, Some(above), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

/// Puts it below that one again if it is not. When Windows places the taskbar anew, those that belong to it change places.
pub fn keep_below(h: HWND, above: HWND) {
    let mut higher = std::iter::successors(Some(h), |w| unsafe { GetWindow(*w, GW_HWNDPREV) }.ok()).skip(1);
    if !higher.any(|w| w == above) {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
        let _ = unsafe { SetWindowPos(h, Some(above), 0, 0, 0, 0, flags) };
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
    pretend!(|d| {
        d.settings_minimised.set(d.settings_minimised.get() && h != d.own());
        d.return_to(h);
    });
    unsafe {
        if IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        }
        let _ = SetForegroundWindow(h);
    }
}

pub fn minimise(h: HWND) {
    pretend!(|d| d.settings_minimised.set(d.settings_minimised.get() || h == d.own()));
    let _ = unsafe { ShowWindow(h, SW_MINIMIZE) };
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

/// Whether the topmost window at this point belongs to CountLet.
pub fn ours_at((x, y): (i32, i32)) -> bool {
    pretend!(|d| !d.mouse_elsewhere.get());
    let mut id = 0;
    unsafe { GetWindowThreadProcessId(WindowFromPoint(POINT { x, y }), Some(&mut id)) };
    id == std::process::id()
}

/// Hides a window without closing it: it keeps its place and its contents, and clicks pass through.
pub fn conceal(h: HWND, on: bool) {
    pretend!(|d| d.concealed.set(on && h == d.own()));
    let on = windows::core::BOOL::from(on);
    let _ = unsafe { DwmSetWindowAttribute(h, DWMWA_CLOAK, (&raw const on).cast(), size_of_val(&on) as u32) };
}

/// The window has not been closed, but may be minimised.
pub fn is_there(h: HWND) -> bool {
    pretend!(|d| d.is_other(h));
    unsafe { IsWindow(Some(h)).as_bool() }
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

/// What a window has to follow in the order of windows to lie directly above `under`. Nothing if it does already.
fn place_over(h: HWND, under: HWND) -> Option<HWND> {
    let above = unsafe { GetWindow(under, GW_HWNDPREV) }.ok();
    (above != Some(h)).then(|| above.unwrap_or(HWND_TOP))
}

/// Puts a floating window directly above the taskbar, and below whatever covers that, such as a frozen screen. Other
/// windows of ours that belong to the taskbar lie partly behind this one, so they stay below it.
pub fn raise_over(h: HWND, taskbar: HWND) {
    let is_part = |w: HWND| {
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(w, Some(&mut process)) };
        process == std::process::id() && unsafe { GetAncestor(w, GA_ROOTOWNER) } == taskbar
    };
    let above = |w: &HWND| unsafe { GetWindow(*w, GW_HWNDPREV) }.ok();
    let parts = std::iter::successors(above(&taskbar), above).take_while(|w| *w == h || is_part(*w));
    let under = parts.filter(|w| *w != h).last().unwrap_or(taskbar);
    if let Some(above) = place_over(h, under) {
        // The taskbar owns it. To place that as well takes Windows ten times as long.
        let alone = SWP_NOOWNERZORDER | SWP_NOSENDCHANGING;
        let _ = unsafe { SetWindowPos(h, Some(above), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | alone) };
    }
}

/// Puts a window directly above another one, so that what lies above that also lies above this.
pub fn lay_over(h: HWND, under: HWND, r: Rect) {
    unsafe {
        let above = place_over(h, under);
        let stays = if above.is_none() { SWP_NOZORDER } else { SET_WINDOW_POS_FLAGS(0) };
        // On another screen Windows changes the size once more.
        for _ in 0..2 {
            let _ = SetWindowPos(h, above, r.x, r.y, r.w, r.h, SWP_NOACTIVATE | stays);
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
    pretend!(|_d| h);
    let root = unsafe { GetAncestor(h, GA_ROOTOWNER) };
    if root.is_invalid() { h } else { root }
}

pub fn is_maximised(h: HWND) -> bool {
    pretend!(|d| h == d.own() && d.settings_maximised.get());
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

/// The visible frame of a window, without the invisible edges Windows adds for resizing.
pub fn frame(h: HWND) -> Option<Rect> {
    pretend!(|d| d.frame(h));
    let mut r = RECT::default();
    let size = size_of_val(&r) as u32;
    unsafe { DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut r).cast(), size) }.ok()?;
    Some(from_rect(r)).filter(|r| r.w > 0 && r.h > 0)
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
    pretend!(|d| d.raised.set(d.raised.get() + 1));
    unsafe {
        let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}
