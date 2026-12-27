//! Opening files, folders and addresses, and what Windows tells about itself.

use windows::{core::{w, HSTRING}, Win32::{System::{Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS}, Registry::*, SystemInformation::GetSystemWindowsDirectoryW}, UI::{Shell::ShellExecuteW, WindowsAndMessaging::*}}};

/// Shows a folder in File Explorer.
pub fn open_folder(folder: &std::path::Path) {
    pretend!(|d| d.opened.borrow_mut().push(folder.display().to_string()));
    if let Some(explorer) = explorer() {
        let _ = std::process::Command::new(explorer).arg(folder).spawn();
    }
}

/// Opens a file or an address in the app that the user has chosen for it. False if that did not work.
pub fn open(what: &str) -> bool {
    pretend!(|d| {
        d.opened.borrow_mut().push(what.into());
        d.can_open.get()
    });
    let done = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(what), None, None, SW_SHOWNORMAL) };
    // Numbers up to 32 are errors.
    done.0 as isize > 32
}

/// With its whole path. The name alone would also find a file that someone put beside CountLet.
fn explorer() -> Option<std::path::PathBuf> {
    let mut text = [0u16; 260];
    let len = unsafe { GetSystemWindowsDirectoryW(Some(&mut text)) } as usize;
    let folder = text.get(..len).filter(|t| !t.is_empty())?;
    Some(std::path::PathBuf::from(String::from_utf16(folder).ok()?).join("explorer.exe"))
}

/// Such as "11, build 26300".
pub fn version() -> String {
    let mut text = [0u16; 32];
    let mut size = size_of_val(&text) as u32;
    let key = w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
    let out = Some(text.as_mut_ptr().cast());
    let read = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key, w!("CurrentBuildNumber"), RRF_RT_REG_SZ, None, out, Some(&mut size)) };
    let end = text.iter().position(|c| *c == 0).filter(|_| read.is_ok()).unwrap_or(0);
    match String::from_utf16_lossy(&text[..end]).parse::<u32>() {
        Ok(build) => format!("{}, build {build}", if build >= 22000 { 11 } else { 10 }),
        Err(_) => "unknown".into(),
    }
}

/// Whether the user wants movement. Windows has a switch for it.
pub fn animations() -> bool {
    pretend!(|d| {
        let _ = d;
        false
    });
    let mut on = windows::core::BOOL::from(true);
    let _ = unsafe {
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), Default::default())
    };
    on.as_bool()
}

/// Whether the plants in the settings window are painted, and whether they also move. They do not if the user wants no
/// movement, or while Windows saves the battery.
pub fn plants() -> Option<bool> {
    pretend!(|d| d.plants.get());
    let mut power = SYSTEM_POWER_STATUS::default();
    let saves = unsafe { GetSystemPowerStatus(&mut power) }.is_ok() && power.SystemStatusFlag == 1;
    Some(animations() && !saves)
}

/// Tells the user why CountLet stopped. There is no other place to show it.
pub fn report_failure(what: &str, why: &str) {
    let text = HSTRING::from(format!("{what}\n\n{why}"));
    unsafe { MessageBoxW(None, &text, w!("CountLet"), MB_OK | MB_ICONERROR) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explorer_is_the_one_of_windows() {
        let path = explorer().unwrap();
        assert!(path.is_absolute() && path.is_file(), "{path:?}");
        assert_eq!(path.parent().unwrap().as_os_str().to_ascii_lowercase(), std::env::var_os("SystemRoot").unwrap().to_ascii_lowercase());
    }
}
