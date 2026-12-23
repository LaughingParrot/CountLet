//! Opening Countlet when the user signs in, through their own `Run` list.

use crate::diag;
use countlet_core::health::Problem;
use std::{
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
};
use windows::{
    core::{w, Result, PCWSTR},
    Win32::{Foundation::ERROR_FILE_NOT_FOUND, System::Registry::*},
};

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
/// Where Windows notes that the user switched an entry off in Task Manager.
const APPROVED: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");
const NAME: PCWSTR = w!("Countlet");

/// Whether Windows will open this copy of Countlet.
pub fn is_on() -> bool {
    std::env::current_exe().is_ok_and(|exe| is_on_in(RUN, APPROVED, &exe))
}

/// Whether the entry is for this copy, even if the user switched it off in Task Manager.
pub fn is_entered() -> bool {
    std::env::current_exe().is_ok_and(|exe| entry(RUN).is_some_and(|e| e.as_os_str().eq_ignore_ascii_case(&exe)))
}

pub fn set(on: bool) -> Result<()> {
    set_in(RUN, APPROVED, &std::env::current_exe()?, on)
}

/// After Countlet has been moved, the entry still names the old place. This corrects it.
pub fn repair() {
    if let Ok(exe) = std::env::current_exe() {
        repair_in(RUN, APPROVED, &exe);
    }
}

fn repair_in(run: PCWSTR, approved: PCWSTR, exe: &Path) {
    if entry(run).is_some_and(|old| !old.exists()) && !is_disabled(approved) {
        if let Err(e) = set_in(run, approved, exe, true) {
            diag::failed(Problem::StartupSet, e.code().0);
        }
    }
}

/// The program that the entry opens.
fn entry(run: PCWSTR) -> Option<PathBuf> {
    let mut text = [0u16; 1024];
    let mut size = size_of_val(&text) as u32;
    let out = Some(text.as_mut_ptr().cast());
    unsafe { RegGetValueW(HKEY_CURRENT_USER, run, NAME, RRF_RT_REG_SZ, None, out, Some(&mut size)) }.ok().ok()?;
    let end = text.iter().position(|c| *c == 0)?;
    Some(PathBuf::from(String::from_utf16(&text[..end]).ok()?.trim_matches('"')))
}

fn is_disabled(approved: PCWSTR) -> bool {
    let (mut state, mut size) = ([0u8; 12], 12u32);
    let out = Some(state.as_mut_ptr().cast());
    let known = unsafe { RegGetValueW(HKEY_CURRENT_USER, approved, NAME, RRF_RT_ANY, None, out, Some(&mut size)) };
    // An odd first byte means disabled.
    known.is_ok() && state[0] % 2 == 1
}

fn is_on_in(run: PCWSTR, approved: PCWSTR, exe: &Path) -> bool {
    entry(run).is_some_and(|e| e.as_os_str().eq_ignore_ascii_case(exe)) && !is_disabled(approved)
}

fn set_in(run: PCWSTR, approved: PCWSTR, exe: &Path, on: bool) -> Result<()> {
    let remove = |key| match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, NAME) } {
        ERROR_FILE_NOT_FOUND => Ok(()),
        code => code.ok(),
    };
    remove(approved)?;
    if !on {
        return remove(run);
    }
    let mut line: Vec<u16> = exe.as_os_str().encode_wide().collect();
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
        let (here, moved) = (std::env::current_exe().unwrap(), PathBuf::from("C:\\gone\\Countlet.exe"));
        let is_on_in = |r, a| super::is_on_in(r, a, &here);
        let set_in = |r, a, on| super::set_in(r, a, &here, on);
        let before = is_on_in(r, a);
        repair_in(r, a, &here);
        let not_added = !is_on_in(r, a);
        set_in(r, a, true).unwrap();
        let after = is_on_in(r, a);
        super::set_in(r, a, &moved, true).unwrap();
        let elsewhere = is_on_in(r, a);
        repair_in(r, a, &here);
        let repaired = is_on_in(r, a);
        // Another copy that still exists is left alone.
        let other = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("notepad.exe");
        super::set_in(r, a, &other, true).unwrap();
        repair_in(r, a, &here);
        let kept = super::is_on_in(r, a, &other);
        set_in(r, a, true).unwrap();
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
        assert_eq!([not_added, elsewhere, repaired, kept], [true, false, true, true]);
        assert_eq!([before, after, disabled, again, end], [false, true, false, true, false]);
    }
}
