//! Whether Windows hides the keys and mouse buttons from us because an app with more rights is in front.

use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use windows::Win32::{
    Foundation::HANDLE,
    Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY},
    System::Threading::{GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION},
    UI::WindowsAndMessaging::GetForegroundWindow,
};

/// Such as Task Manager, which Windows starts with administrator rights.
pub fn is_shut_out() -> bool {
    super::program::owner(unsafe { GetForegroundWindow() }).is_some_and(has_more_than_we)
}

fn has_more_than_we(pid: u32) -> bool {
    // An app that may not even be asked has more.
    pid != std::process::id() && !has_all(unsafe { GetCurrentProcess() }).unwrap_or(false) && of(pid).unwrap_or(true)
}

fn of(pid: u32) -> Option<bool> {
    let process = unsafe { OwnedHandle::from_raw_handle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?.0) };
    has_all(HANDLE(process.as_raw_handle()))
}

fn has_all(process: HANDLE) -> Option<bool> {
    let (mut token, mut answer, mut size) = (HANDLE::default(), TOKEN_ELEVATION::default(), 0);
    unsafe {
        OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
        let _close = OwnedHandle::from_raw_handle(token.0);
        let room = size_of_val(&answer) as u32;
        GetTokenInformation(token, TokenElevation, Some((&raw mut answer).cast()), room, &mut size).ok()?;
    }
    Some(answer.TokenIsElevated != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_itself_has_more_rights_than_a_normal_app() {
        let ours = has_all(unsafe { GetCurrentProcess() }).expect("our own rights are known");
        assert!(!has_more_than_we(std::process::id()));
        // The process "System" is always number 4.
        assert_eq!(has_more_than_we(4), !ours);
    }
}
