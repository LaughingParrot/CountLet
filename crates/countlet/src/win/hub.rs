//! One hidden window that receives news from Windows: shortcuts, screen and theme changes.

use crate::diag;
use countlet_core::{hotkey::Hotkey, log::Deed};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};
use windows::{
    core::{w, BOOL, PCWSTR},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        Graphics::Gdi::{RedrawWindow, RDW_INTERNALPAINT, RDW_UPDATENOW},
        System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
        UI::WindowsAndMessaging::*,
    },
};

#[derive(Debug, Clone, PartialEq)]
pub enum News {
    Hotkey(i32),
    /// Monitors, resolution, taskbar, theme, or waking from sleep.
    Surroundings,
    /// The next change is overdue, because an open menu holds up the usual timer.
    Overdue,
    /// A right click on the tray icon.
    TrayRightClick,
    /// The mouse points at the tray icon.
    TrayPointed,
    /// Someone opened CountLet again.
    OpenedAgain,
    /// A key pressed while recording a shortcut.
    Key(Hotkey),
    /// The name of the file the user chose, nothing if they cancelled, or why it cannot be used.
    OwnSound(Result<Option<String>, &'static str>),
    /// The app that the user has shown, or why it is none.
    AppChosen(Result<crate::usage::store::KnownApp, &'static str>),
    /// Icons of apps by their file names.
    Icons(Vec<(String, Option<super::icons::Icon>)>),
    /// Where the user wants a table to be saved.
    PlaceChosen(std::path::PathBuf),
    /// The user signs out or Windows shuts down. Given at once, because CountLet ends right after it.
    Ending,
    /// Something failed that the user should know about.
    Failure,
    /// The user answered a note in the notification centre.
    Noted(super::toast::Answer),
    /// An answer from usage tracking.
    Usage(crate::usage::Report),
    /// The latest release of CountLet, or nothing if GitHub could not be asked.
    Release(Option<countlet_core::update::Release>),
    /// Its installer, or nothing if it could not be loaded.
    Installer(Option<std::path::PathBuf>),
    /// A call has begun or ended.
    Call(bool),
    /// A browser with the extension has said something, or its window asks.
    Extension(isize, super::link::Word),
    /// Esc was pressed in a break.
    LeaveBreak,
    /// The settings window lost the keyboard while recording.
    KeysLost,
    /// Another window is in front.
    Front(isize),
    /// The window under the widget moved.
    Moved(isize),
    /// The window under the widget was closed, hidden or minimised.
    Gone(isize),
    /// The window under the pause screen moved, opened, closed or came to the front.
    Covered,
    /// What was found out about a title bar or the taskbar.
    Bar(super::reader::Found),
}

pub const CLASS: PCWSTR = w!("CountLetHub");
pub const OPENED_AGAIN: u32 = WM_APP + 1;

type Listener = Rc<dyn Fn(News)>;
thread_local! {
    static LISTENER: RefCell<Option<Listener>> = const { RefCell::new(None) };
    static WINDOW: Cell<Option<HWND>> = const { Cell::new(None) };
}

const BACKUP: usize = 1;
const FRAMES: usize = 2;

/// Must be called on the interface thread. The listener runs later, never inside a Windows callback.
pub fn start(listener: impl Fn(News) + 'static) -> windows::core::Result<HWND> {
    LISTENER.set(Some(Rc::new(listener)));
    unsafe {
        let instance = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(on_message),
            hInstance: instance,
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassW(&class);
        // A normal hidden window, because message-only windows are not told about screen changes.
        let hub =
            CreateWindowExW(WS_EX_TOOLWINDOW, CLASS, CLASS, WS_POPUP, 0, 0, 0, 0, None, None, Some(instance), None)?;
        WINDOW.set(Some(hub));
        Ok(hub)
    }
}

/// Where Windows sends the presses of shortcuts.
pub fn window() -> Option<HWND> {
    WINDOW.get()
}

/// While a menu is open or a window is dragged by its header, the usual timers wait.
/// A Windows timer still runs, so it steps in a moment after the next change was due.
/// Normally it is set again before it fires and costs nothing.
pub fn backup(next: Option<Duration>) {
    let Some(hub) = WINDOW.get() else { return };
    unsafe {
        if let Some(wait) = next {
            let ms = (wait + Duration::from_millis(200)).as_millis().min(i32::MAX as u128) as u32;
            SetTimer(Some(hub), BACKUP, ms, None);
        } else {
            let _ = KillTimer(Some(hub), BACKUP);
        }
    }
}

pub fn tell(news: News) {
    let _ = slint::invoke_from_event_loop(move || {
        // In a test the time goes faster than for the thread that watches the real desktop.
        #[cfg(test)]
        if matches!(news, News::Usage(crate::usage::Report::Ahead(_))) {
            return;
        }
        let listener = LISTENER.with_borrow(Clone::clone);
        if let Some(f) = listener {
            f(news);
        }
    });
}

/// Draws whatever has changed in CountLet's windows, without waiting for the event loop.
fn draw_all() {
    unsafe extern "system" fn draw(h: HWND, _: LPARAM) -> BOOL {
        unsafe {
            if IsWindowVisible(h).as_bool() {
                let _ = RedrawWindow(Some(h), None, None, RDW_INTERNALPAINT | RDW_UPDATENOW);
            }
        }
        true.into()
    }
    let _ = unsafe { EnumThreadWindows(GetCurrentThreadId(), Some(draw), LPARAM(0)) };
}

/// Whether a menu is open or a window is being dragged by its header.
fn held_up() -> bool {
    let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    let known = unsafe { GetGUIThreadInfo(GetCurrentThreadId(), &mut info) }.is_ok();
    known && info.flags.0 & (GUI_INMENUMODE | GUI_POPUPMENUMODE | GUI_INMOVESIZE).0 != 0
}

unsafe extern "system" fn on_message(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_HOTKEY => tell(News::Hotkey(w.0 as i32)),
        WM_POWERBROADCAST if w.0 as u32 == PBT_APMSUSPEND => diag::did(Deed::Asleep),
        WM_POWERBROADCAST if w.0 as u32 == PBT_APMRESUMEAUTOMATIC => {
            diag::did(Deed::Awake);
            tell(News::Surroundings);
        }
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE | WM_POWERBROADCAST => tell(News::Surroundings),
        WM_TIMER if w.0 == BACKUP => {
            // Once only: the listener sets it again.
            unsafe {
                let _ = KillTimer(Some(hwnd), BACKUP);
                SetTimer(Some(hwnd), FRAMES, 15, None);
            }
            tell(News::Overdue);
        }
        // Any call into the event loop moves its timers and animations on. Drawing must be asked for as well.
        WM_TIMER if w.0 == FRAMES => {
            if !held_up() {
                let _ = unsafe { KillTimer(Some(hwnd), FRAMES) };
            }
            draw_all();
            let _ = slint::invoke_from_event_loop(|| {});
        }
        // Sent to every window by programs that want CountLet to end, such as an installer.
        WM_CLOSE => {
            let _ = slint::quit_event_loop();
        }
        WM_ENDSESSION if w.0 != 0 => {
            let listener = LISTENER.with_borrow(Clone::clone);
            if let Some(f) = listener {
                f(News::Ending);
            }
        }
        OPENED_AGAIN => tell(News::OpenedAgain),
        WM_COPYDATA => {
            let Some((relay, word)) = super::link::heard(w, l) else { return LRESULT(0) };
            tell(News::Extension(relay, word));
        }
        _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
    LRESULT(1)
}
