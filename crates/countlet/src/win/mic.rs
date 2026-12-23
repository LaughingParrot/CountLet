//! Whether an app is using the microphone, which means a call. Windows notes that for its own privacy page.

use windows::{
    core::{w, HSTRING, PCWSTR, PWSTR},
    Win32::System::Registry::*,
};

const APPS: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\microphone");

struct Key(HKEY);

impl Key {
    fn open(parent: HKEY, name: PCWSTR) -> Option<Key> {
        let mut key = HKEY::default();
        unsafe { RegOpenKeyExW(parent, name, None, KEY_READ, &mut key) }.ok().ok()?;
        Some(Key(key))
    }

    fn children(&self) -> Vec<HSTRING> {
        let mut all = Vec::new();
        loop {
            // No name of a key is longer.
            let mut name = [0u16; 256];
            let mut len = name.len() as u32;
            let out = Some(PWSTR(name.as_mut_ptr()));
            if unsafe { RegEnumKeyExW(self.0, all.len() as u32, out, &mut len, None, None, None, None) }.is_err() {
                return all;
            }
            all.push(HSTRING::from_wide(&name[..len as usize]));
        }
    }

    fn number(&self, name: PCWSTR) -> Option<u64> {
        let (mut n, mut size) = (0u64, 8u32);
        let out = Some((&raw mut n).cast());
        unsafe { RegGetValueW(self.0, None, name, RRF_RT_REG_QWORD, None, out, Some(&mut size)) }.ok().ok()?;
        Some(n)
    }

    /// It has begun and not ended.
    fn is_in_use(&self) -> bool {
        self.number(w!("LastUsedTimeStart")).is_some_and(|t| t > 0) && self.number(w!("LastUsedTimeStop")) == Some(0)
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

/// Which app it is stays unknown to the rest of Countlet.
pub fn is_in_use() -> bool {
    in_use_below(HKEY_CURRENT_USER, APPS)
}

/// Desktop apps have a list of their own, one level deeper.
fn in_use_below(parent: HKEY, name: PCWSTR) -> bool {
    let Some(all) = Key::open(parent, name) else { return false };
    all.children().iter().any(|app| {
        let desktop = *app == "NonPackaged";
        let name = PCWSTR(app.as_ptr());
        if desktop { in_use_below(all.0, name) } else { Key::open(all.0, name).is_some_and(|k| k.is_in_use()) }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_microphone_in_use_is_found() {
        let name = format!("Software\\CountletTest-mic-{}", std::process::id());
        let root = HSTRING::from(&name);
        let set = |app: &str, start: u64, stop: u64| {
            let key = HSTRING::from(format!("{name}\\{app}"));
            for (name, n) in [(w!("LastUsedTimeStart"), start), (w!("LastUsedTimeStop"), stop)] {
                let done = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &key, name, REG_QWORD.0, Some((&raw const n).cast()), 8) };
                assert!(done.is_ok());
            }
        };
        let used = || in_use_below(HKEY_CURRENT_USER, PCWSTR(root.as_ptr()));
        assert!(!used());
        set("Store_app", 5, 9);
        set("NonPackaged\\C:#Call.exe", 5, 9);
        assert!(!used());
        set("NonPackaged\\C:#Call.exe", 20, 0);
        assert!(used());
        set("NonPackaged\\C:#Call.exe", 20, 30);
        set("Store_app", 40, 0);
        assert!(used());
        assert!(unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &root) }.is_ok());
        is_in_use();
    }
}
