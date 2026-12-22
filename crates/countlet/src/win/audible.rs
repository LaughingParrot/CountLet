//! Whether a program is playing sound, so that watching a video does not count as being away.

use super::program::{all, Listed};
use std::{collections::HashMap, thread::sleep, time::Duration};
use windows::{
    core::{Interface, Result},
    Win32::{
        Media::Audio::{
            eRender, AudioSessionStateActive, Endpoints::IAudioMeterInformation, IAudioSessionControl2,
            IAudioSessionManager2, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
        },
        System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED},
    },
};

const LOOKS: usize = 10;
const BETWEEN: Duration = Duration::from_millis(100);

/// Takes up to a second, because sound can pause for a moment. Call it on a thread of its own.
pub fn is_audible(exe: &str) -> bool {
    unsafe {
        let started = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let found = look(exe).unwrap_or(false);
        if started {
            CoUninitialize();
        }
        found
    }
}

unsafe fn look(exe: &str) -> Result<bool> {
    let meters = meters_of(exe)?;
    if meters.is_empty() {
        return Ok(false);
    }
    for i in 0..LOOKS {
        if i > 0 {
            sleep(BETWEEN);
        }
        if meters.iter().any(|m| m.GetPeakValue().is_ok_and(|level| level > 0.0)) {
            return Ok(true);
        }
    }
    Ok(false)
}

unsafe fn meters_of(exe: &str) -> Result<Vec<IAudioMeterInformation>> {
    let programs = all();
    let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let devices = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
    let mut meters = Vec::new();
    for d in 0..devices.GetCount()? {
        // One broken device must not hide the others.
        let Ok(manager) = devices.Item(d).and_then(|d| d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)) else {
            continue;
        };
        let Ok(sessions) = manager.GetSessionEnumerator() else { continue };
        for s in 0..sessions.GetCount().unwrap_or(0) {
            let Ok(session) = sessions.GetSession(s).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
            let active = session.GetState().is_ok_and(|s| s == AudioSessionStateActive);
            if active && session.GetProcessId().is_ok_and(|pid| belongs(pid, exe, &programs)) {
                meters.extend(session.cast::<IAudioMeterInformation>());
            }
        }
    }
    Ok(meters)
}

/// Apps built on Windows' browser play their sound in this helper, which they started.
/// Any other program that an app started, such as a game from its shop, is an app of its own.
const HELPER: &str = "msedgewebview2.exe";

fn belongs(mut pid: u32, exe: &str, programs: &HashMap<u32, Listed>) -> bool {
    for _ in 0..4 {
        let Some(p) = programs.get(&pid) else { return false };
        if p.exe.eq_ignore_ascii_case(exe) {
            return true;
        }
        if !p.exe.eq_ignore_ascii_case(HELPER) {
            return false;
        }
        pid = p.parent;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_is_not_audible() {
        assert!(!is_audible("no-such-program.exe"));
    }

    #[test]
    fn a_helper_belongs_to_its_app() {
        let list = |items: &[(u32, u32, &str)]| -> HashMap<u32, Listed> {
            items.iter().map(|&(pid, parent, exe)| (pid, Listed { exe: exe.into(), parent })).collect()
        };
        let all = list(&[(1, 0, "explorer.exe"), (2, 1, "Teams.exe"), (3, 2, "msedgewebview2.exe"), (4, 4, "msedgewebview2.exe"), (5, 1, "Spotify.exe")]);
        assert!(belongs(3, "teams.exe", &all) && belongs(2, "teams.exe", &all));
        // Nearly every app was started by Explorer.
        assert!(!belongs(5, "explorer.exe", &all) && !belongs(3, "explorer.exe", &all));
        assert!(!belongs(1, "teams.exe", &all) && !belongs(4, "teams.exe", &all) && !belongs(9, "teams.exe", &all));
    }
}
