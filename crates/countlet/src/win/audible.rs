//! Whether a program is playing sound, so that watching a video does not count as being away.

use super::program::{self, all, Listed, Place};
use std::{collections::HashMap, thread::sleep, time::Duration};
use windows::{
    core::{Interface, Result},
    Win32::{
        Media::Audio::{
            eRender, AudioSessionStateActive, AudioSessionStateExpired, EDataFlow, Endpoints::IAudioMeterInformation,
            IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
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
    Ok(sessions_of(exe)?.iter().filter(|s| runs(s)).filter_map(|s| s.cast().ok()).collect())
}

/// It plays or records now, though maybe only silence.
pub fn runs(s: &IAudioSessionControl2) -> bool {
    unsafe { s.GetState() }.is_ok_and(|s| s == AudioSessionStateActive)
}

/// All sound of a program that has not ended, also what is silent now.
pub fn sessions_of(exe: &str) -> Result<Vec<IAudioSessionControl2>> {
    let programs = all();
    let mut found = sessions(eRender)?;
    found.retain(|s| unsafe { s.GetProcessId() }.is_ok_and(|pid| chain(pid, &programs, &program::place).iter().any(|e| e.eq_ignore_ascii_case(exe))));
    Ok(found)
}

/// What all programs do with the speakers (`eRender`) or the microphones (`eCapture`) and have not ended.
pub fn sessions(way: EDataFlow) -> Result<Vec<IAudioSessionControl2>> {
    unsafe { find_sessions(way) }
}

unsafe fn find_sessions(way: EDataFlow) -> Result<Vec<IAudioSessionControl2>> {
    let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let devices = devices.EnumAudioEndpoints(way, DEVICE_STATE_ACTIVE)?;
    let mut found = Vec::new();
    for d in 0..devices.GetCount()? {
        // One broken device must not hide the others.
        let Ok(manager) = devices.Item(d).and_then(|d| d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)) else {
            continue;
        };
        let Ok(sessions) = manager.GetSessionEnumerator() else { continue };
        for s in 0..sessions.GetCount().unwrap_or(0) {
            let Ok(session) = sessions.GetSession(s).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
            if session.GetState().is_ok_and(|s| s != AudioSessionStateExpired) {
                found.push(session);
            }
        }
    }
    Ok(found)
}

/// Apps built on Windows' browser play their sound in this helper, which they started.
const HELPER: &str = "msedgewebview2.exe";
const DEEPEST: usize = 8;

/// The file name of the app that a program works for, which is often the program itself.
pub fn owner(pid: u32, programs: &HashMap<u32, Listed>, place: &dyn Fn(u32) -> Place) -> Option<String> {
    chain(pid, programs, place).pop()
}

/// The program and those it works for, the app last. A helper works for the app that has started it: another copy of
/// the same file, Windows' browser, or a program right beside it. Any other program that an app has started, such as a
/// game from its shop, is an app of its own.
fn chain(mut pid: u32, programs: &HashMap<u32, Listed>, place: &dyn Fn(u32) -> Place) -> Vec<String> {
    let mut found = Vec::new();
    let mut now = programs.get(&pid);
    while let Some(p) = now.filter(|_| found.len() < DEEPEST) {
        found.push(p.exe.clone());
        now = programs.get(&p.parent).filter(|above| {
            if p.parent == pid || above.exe.eq_ignore_ascii_case("explorer.exe") {
                return false;
            }
            let (own, its) = (place(pid), place(p.parent));
            // Windows gives the number of an ended program to a new one.
            let reused = own.opened.zip(its.opened).is_some_and(|(own, its)| its > own);
            let beside = own.folder.is_some() && own.folder == its.folder;
            !reused && (above.exe.eq_ignore_ascii_case(&p.exe) || p.exe.eq_ignore_ascii_case(HELPER) || beside)
        });
        pid = p.parent;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// For looking at one's own computer.
    #[test]
    #[ignore = "needs a program with sound"]
    fn sound_of() {
        let exe = std::env::var("COUNTLET_EXE").unwrap();
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.unwrap();
        for s in sessions_of(&exe).unwrap() {
            let v: windows::Win32::Media::Audio::ISimpleAudioVolume = s.cast().unwrap();
            let c: windows::Win32::Media::Audio::IChannelAudioVolume = s.cast().unwrap();
            let n = unsafe { c.GetChannelCount() }.unwrap();
            if let Ok(to) = std::env::var("COUNTLET_LEVEL") {
                (0..n).for_each(|i| unsafe { c.SetChannelVolume(i, to.parse().unwrap(), std::ptr::null()) }.unwrap());
            }
            let levels: Vec<f32> = (0..n).map(|i| unsafe { c.GetChannelVolume(i) }.unwrap()).collect();
            let peak = unsafe { s.cast::<IAudioMeterInformation>().unwrap().GetPeakValue() }.unwrap();
            println!("session muted={} levels {levels:?} peak {}", unsafe { v.GetMute() }.unwrap().as_bool(), peak > 0.0);
        }
    }

    #[test]
    fn silence_is_not_audible() {
        assert!(!is_audible("no-such-program.exe"));
    }

    fn owner_of(pid: u32, items: &[(u32, u32, &str, &str, i64)]) -> Option<String> {
        let all = items.iter().map(|&(pid, parent, exe, ..)| (pid, Listed { exe: exe.into(), parent })).collect();
        owner(pid, &all, &|pid| {
            let i = items.iter().find(|i| i.0 == pid);
            let folder = i.filter(|i| !i.3.is_empty()).map(|i| i.3.into());
            Place { folder, opened: i.map(|i| i.4) }
        })
    }

    #[test]
    fn a_helper_belongs_to_its_app() {
        let all = [
            (1, 0, "explorer.exe", "", 0),
            (2, 1, "Teams.exe", "t", 1),
            (3, 2, "msedgewebview2.exe", "w", 2),
            (4, 3, "msedgewebview2.exe", "w", 3),
            (5, 5, "msedgewebview2.exe", "w", 1),
            (6, 1, "Spotify.exe", "s", 1),
            (7, 6, "Spotify.exe", "s", 2),
            (8, 6, "sound.exe", "s", 2),
        ];
        let owners = [2, 3, 4, 5, 6, 7, 8, 9].map(|pid| owner_of(pid, &all));
        let owners = owners.each_ref().map(|o| o.as_deref().unwrap_or_default());
        let (t, s) = ("Teams.exe", "Spotify.exe");
        assert_eq!(owners, [t, t, t, "msedgewebview2.exe", s, s, s, ""]);
    }

    #[test]
    fn a_game_does_not_belong_to_its_shop() {
        let all = [(1, 0, "shop.exe", "shop", 0), (2, 1, "game.exe", "shop/games/one", 1), (3, 1, "tool.exe", "", 1)];
        assert_eq!(owner_of(2, &all).as_deref(), Some("game.exe"));
        assert_eq!(owner_of(3, &all).as_deref(), Some("tool.exe"));
    }

    #[test]
    fn a_reused_number_is_no_parent() {
        let all = [(1, 0, "new.exe", "a", 9), (2, 1, "old.exe", "a", 1)];
        assert_eq!(owner_of(2, &all).as_deref(), Some("old.exe"));
    }
}
