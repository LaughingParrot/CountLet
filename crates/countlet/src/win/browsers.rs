//! Which browsers this computer has. Every browser tells Windows about itself, so that it can be the standard one.

use windows::{
    core::HSTRING,
    Win32::{
        Foundation::ERROR_SUCCESS,
        System::Registry::{RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_SZ},
    },
};

const LIST: &str = "SOFTWARE\\Clients\\StartMenuInternet";

/// The file name in a command such as `"C:\Program Files\A\a.exe" --new`.
fn exe_of(command: &str) -> Option<String> {
    let command = command.trim();
    let path = command.strip_prefix('"').map_or(command, |c| c.split('"').next().unwrap_or(c));
    let file = path.rsplit(['\\', '/']).next()?.trim();
    (file.len() > 4 && file.to_lowercase().ends_with(".exe")).then(|| file.to_owned())
}

fn names_in(root: HKEY) -> Vec<String> {
    let mut key = HKEY::default();
    if unsafe { RegOpenKeyExW(root, &HSTRING::from(LIST), None, KEY_READ, &mut key) } != ERROR_SUCCESS {
        return Vec::new();
    }
    let mut all = Vec::new();
    for i in 0..64 {
        let mut name = [0u16; 256];
        let mut len = name.len() as u32;
        let end = unsafe { RegEnumKeyExW(key, i, Some(windows::core::PWSTR(name.as_mut_ptr())), &mut len, None, None, None, None) };
        if end != ERROR_SUCCESS {
            break;
        }
        all.push(String::from_utf16_lossy(&name[..len as usize]));
    }
    let _ = unsafe { RegCloseKey(key) };
    all
}

/// The file names of all browsers that this user can start.
pub fn installed() -> Vec<String> {
    let mut all = Vec::new();
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        for name in names_in(root) {
            let path = HSTRING::from(format!("{LIST}\\{name}\\shell\\open\\command"));
            let mut text = [0u16; 1024];
            let mut size = size_of_val(&text) as u32;
            let out = Some(text.as_mut_ptr().cast());
            if unsafe { RegGetValueW(root, &path, None, RRF_RT_REG_SZ, None, out, Some(&mut size)) } != ERROR_SUCCESS {
                continue;
            }
            let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
            all.extend(exe_of(&String::from_utf16_lossy(&text[..end])));
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_in_a_command() {
        let exe = |c| exe_of(c);
        assert_eq!(exe("\"C:\\Program Files\\Fox\\firefox.exe\"").as_deref(), Some("firefox.exe"));
        assert_eq!(exe("\"C:\\A b\\a.exe\" --new \"x.exe\"").as_deref(), Some("a.exe"));
        assert_eq!(exe("C:\\A b\\Chrome.EXE").as_deref(), Some("Chrome.EXE"));
        assert_eq!([exe(""), exe("\"C:\\folder\\\""), exe(".exe")], [None, None, None]);
        assert!(installed().iter().all(|e| !e.contains(['\\', '"'])));
    }
}
