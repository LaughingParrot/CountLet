//! One hidden window that receives news from Windows: shortcuts, screen and theme changes.

use countlet_core::hotkey::Hotkey;
use std::{cell::RefCell, rc::Rc};
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::*,
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum News {
    Hotkey(i32),
    /// Monitors, resolution, taskbar, theme, or waking from sleep.
    Surroundings,
    /// Someone opened Countlet again.
    OpenedAgain,
    /// A key pressed while recording a shortcut.
    Key(Hotkey),
    /// The settings window lost the keyboard while recording.
    KeysLost,
}

pub const CLASS: PCWSTR = w!("CountletHub");
pub const OPENED_AGAIN: u32 = WM_APP + 1;

type Listener = Rc<dyn Fn(News)>;
thread_local!(static LISTENER: RefCell<Option<Listener>> = const { RefCell::new(None) });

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
        CreateWindowExW(WS_EX_TOOLWINDOW, CLASS, CLASS, WS_POPUP, 0, 0, 0, 0, None, None, Some(instance), None)
    }
}

pub fn tell(news: News) {
    let _ = slint::invoke_from_event_loop(move || {
        let listener = LISTENER.with_borrow(Clone::clone);
        if let Some(f) = listener {
            f(news);
        }
    });
}

unsafe extern "system" fn on_message(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_HOTKEY => tell(News::Hotkey(w.0 as i32)),
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE | WM_POWERBROADCAST => tell(News::Surroundings),
        OPENED_AGAIN => tell(News::OpenedAgain),
        _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
    LRESULT(1)
}
