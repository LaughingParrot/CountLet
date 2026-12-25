//! What Windows shows of a browser window without the browser's help: Firefox gives its private windows a group of
//! their own in the taskbar.

use countlet_core::browser::{can_mark_private, marks_private};
use windows::{
    core::{BSTR, GUID},
    Win32::{
        Foundation::{HWND, PROPERTYKEY},
        UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow},
    },
};

/// `PKEY_AppUserModel_ID`.
const GROUP: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid: 5 };

/// Whether Windows shows that this window is private. The windows of all other apps are not even looked at.
pub fn is_private(window: HWND, exe: &str) -> bool {
    can_mark_private(exe) && group(window).is_some_and(|g| marks_private(exe, &g))
}

fn group(window: HWND) -> Option<String> {
    let all: IPropertyStore = unsafe { SHGetPropertyStoreForWindow(window) }.ok()?;
    let value = unsafe { all.GetValue(&GROUP) }.ok()?;
    BSTR::try_from(&value).ok().map(|name| String::from_utf16_lossy(&name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::{
        core::w,
        Win32::{
            System::Com::{CoInitializeEx, StructuredStorage::PROPVARIANT, COINIT_MULTITHREADED},
            UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_POPUP},
        },
    };

    fn hidden(group: Option<&str>) -> HWND {
        unsafe {
            let window =
                CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!(""), WS_POPUP, 0, 0, 1, 1, None, None, None, None).unwrap();
            if let Some(name) = group {
                let all: IPropertyStore = SHGetPropertyStoreForWindow(window).unwrap();
                all.SetValue(&GROUP, &PROPVARIANT::from(name)).unwrap();
                all.Commit().unwrap();
            }
            window
        }
    }

    #[test]
    fn the_signs_of_real_windows() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let private = hidden(Some("X;PrivateBrowsingAUMID"));
        assert!(is_private(private, "firefox.exe") && !is_private(private, "chrome.exe"));
        let (usual, plain) = (hidden(Some("X")), hidden(None));
        assert!(!is_private(usual, "firefox.exe") && !is_private(plain, "firefox.exe"));
        assert!(!is_private(HWND::default(), "firefox.exe"), "a window that is gone");
        for w in [private, usual, plain] {
            unsafe { DestroyWindow(w) }.unwrap();
        }
    }
}
