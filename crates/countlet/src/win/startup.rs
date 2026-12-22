//! Opening Countlet when the user signs in, through their own `Run` list.

use std::os::windows::ffi::OsStrExt;
use windows::{
    core::{w, Result, PCWSTR},
    Win32::{Foundation::ERROR_FILE_NOT_FOUND, System::Registry::*},
};

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
/// Where Windows notes that the user switched an entry off in Task Manager.
const APPROVED: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");
const NAME: PCWSTR = w!("Countlet");

pub fn is_on() -> bool {
    is_on_in(RUN, APPROVED)
}

pub fn set(on: bool) -> Result<()> {
    set_in(RUN, APPROVED, on)
}

fn is_on_in(run: PCWSTR, approved: PCWSTR) -> bool {
    let read = |key, out: Option<*mut _>, size: Option<*mut u32>| unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key, NAME, RRF_RT_ANY, None, out, size)
    };
    let (mut state, mut size) = ([0u8; 12], 12u32);
    let known = read(approved, Some(state.as_mut_ptr().cast()), Some(&mut size)).is_ok();
    // An odd first byte means disabled.
    let disabled = known && state[0] % 2 == 1;
    read(run, None, None).is_ok() && !disabled
}

fn set_in(run: PCWSTR, approved: PCWSTR, on: bool) -> Result<()> {
    let remove = |key| match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, NAME) } {
        ERROR_FILE_NOT_FOUND => Ok(()),
        code => code.ok(),
    };
    remove(approved)?;
    if !on {
        return remove(run);
    }
    let mut line: Vec<u16> = std::env::current_exe()?.as_os_str().encode_wide().collect();
    line.insert(0, b'"'.into());
    line.extend([b'"'.into(), 0]);
    let bytes = line.len() as u32 * 2;
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, run, NAME, REG_SZ.0, Some(line.as_ptr().cast()), bytes) }.ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::HSTRING;

    #[test]
    fn follows_the_registry() {
        let base = format!("Software\\Countlet-test-{}", std::process::id());
        let (run, approved) = (HSTRING::from(format!("{base}\\Run")), HSTRING::from(format!("{base}\\Approved")));
        let (r, a) = (PCWSTR(run.as_ptr()), PCWSTR(approved.as_ptr()));
        let before = is_on_in(r, a);
        set_in(r, a, true).unwrap();
        let after = is_on_in(r, a);
        // Task Manager writes 3 as the first byte for "disabled".
        let off = [3u8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let code = unsafe {
            RegSetKeyValueW(HKEY_CURRENT_USER, a, NAME, REG_BINARY.0, Some(off.as_ptr().cast()), off.len() as u32)
        };
        let disabled = is_on_in(r, a);
        set_in(r, a, true).unwrap();
        let again = is_on_in(r, a);
        set_in(r, a, false).unwrap();
        set_in(r, a, false).unwrap();
        let end = is_on_in(r, a);
        let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(base)) };
        assert!(code.is_ok());
        assert_eq!([before, after, disabled, again, end], [false, true, false, true, false]);
    }
}
