//! What Windows shows of a browser window without the browser's help: whether it is a private one, and in which
//! group of the taskbar it is. Each profile of a browser has a group of its own.

use countlet_core::browser::{is_browser, marks_private};
use windows::{
    core::{BSTR, GUID},
    Win32::{
        Foundation::{HWND, PROPERTYKEY},
        UI::{
            Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow},
            WindowsAndMessaging::GetWindowTextW,
        },
    },
};

/// `PKEY_AppUserModel_ID`.
const GROUP: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid: 5 };
const LONGEST_TITLE: usize = 512;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sign {
    pub private: bool,
    /// Empty if the window names none.
    pub group: String,
}

/// Looks at the window of a browser. Any other app tells nothing.
pub fn sign(window: HWND, exe: &str) -> Sign {
    if !is_browser(exe) {
        return Sign::default();
    }
    let group = group(window).unwrap_or_default();
    Sign { private: marks_private(exe, &title(window), &group), group }
}

fn title(window: HWND) -> String {
    let mut text = [0; LONGEST_TITLE];
    let size = unsafe { GetWindowTextW(window, &mut text) };
    String::from_utf16_lossy(&text[..size.max(0) as usize])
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
        core::{w, PCWSTR},
        Win32::{
            System::Com::{CoInitializeEx, StructuredStorage::PROPVARIANT, COINIT_MULTITHREADED},
            UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_POPUP},
        },
    };

    fn hidden(title: PCWSTR, group: Option<&str>) -> HWND {
        unsafe {
            let window =
                CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), title, WS_POPUP, 0, 0, 1, 1, None, None, None, None).unwrap();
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
        let edge = hidden(w!("New tab - [InPrivate] - Microsoft Edge"), Some("MSEdge"));
        assert_eq!(sign(edge, "msedge.exe"), Sign { private: true, group: "MSEdge".into() });
        assert_eq!(sign(edge, "chrome.exe"), Sign { private: false, group: "MSEdge".into() });
        assert_eq!(sign(edge, "notepad.exe"), Sign::default(), "not even looked at");
        let firefox = hidden(w!(""), Some("X;PrivateBrowsingAUMID"));
        assert!(sign(firefox, "firefox.exe").private);
        let plain = hidden(w!("x"), None);
        assert_eq!(sign(plain, "chrome.exe"), Sign::default());
        assert_eq!(sign(HWND::default(), "chrome.exe"), Sign::default(), "a window that is gone");
        for w in [edge, firefox, plain] {
            unsafe { DestroyWindow(w) }.unwrap();
        }
    }
}
