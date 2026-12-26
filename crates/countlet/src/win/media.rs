//! Pauses what one app plays, and nothing else. Windows knows which app plays. What it plays is not looked at.

use super::{call, program::{behind, Program, Seen}};
use windows::{
    core::{Result, HSTRING, PWSTR},
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Sessions,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Win32::{
        Foundation::{ERROR_SUCCESS, HWND, PROPERTYKEY},
        Storage::Packaging::Appx::GetApplicationUserModelId,
        UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow},
    },
};

/// The name under which Windows knows an app, if a window tells it.
const APP_ID: PROPERTYKEY = PROPERTYKEY { fmtid: windows::core::GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3), pid: 5 };

/// Whether the player that Windows calls `source` is this app. `ids` are other names of the app.
fn owns(source: &str, exe: &str, ids: &[String]) -> bool {
    if source.is_empty() || exe.is_empty() {
        return false;
    }
    if ids.iter().any(|id| id.eq_ignore_ascii_case(source)) {
        return true;
    }
    // Others are called like their file, some with its folder. Browsers may add the profile.
    let (source, exe) = (source.to_lowercase(), exe.to_lowercase());
    let file = source.rsplit('\\').next().unwrap_or_default();
    let stem = exe.strip_suffix(".exe").unwrap_or(&exe);
    file == exe || file == stem || file.strip_prefix(stem).is_some_and(|rest| rest.starts_with(".userdata"))
}

fn ids_of(window: HWND, p: &Program) -> Vec<String> {
    let of_window = || unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(window)?;
        store.GetValue(&APP_ID).map(|v| v.to_string())
    };
    let of_program = || {
        let mut text = [0u16; 256];
        let mut len = text.len() as u32;
        let done = unsafe { GetApplicationUserModelId(p.handle()?, &mut len, Some(PWSTR(text.as_mut_ptr()))) };
        (done == ERROR_SUCCESS).then(|| HSTRING::from_wide(&text[..(len as usize).saturating_sub(1)]).to_string_lossy())
    };
    of_window().ok().into_iter().chain(of_program()).filter(|id| !id.is_empty()).collect()
}

fn playing() -> Result<Vec<Session>> {
    let all = Sessions::RequestAsync()?.join()?.GetSessions()?;
    Ok(all.into_iter().filter(|s| s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|s| s == Status::Playing)).collect())
}

/// What was paused, so that exactly that can go on later.
#[derive(Default)]
pub struct Paused(Vec<Session>);

impl Paused {
    /// Pauses everything that plays now. Waits for the apps.
    pub fn pause_all(&mut self) {
        if call::is_on() {
            return;
        }
        for s in playing().unwrap_or_default() {
            if s.TryPauseAsync().and_then(|o| o.join()) == Ok(true) {
                self.0.push(s);
            }
        }
    }

    /// Lets it go on, unless the user has done something else with it meanwhile.
    pub fn resume(&mut self) {
        for s in self.0.drain(..) {
            let waits = s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()) == Ok(Status::Paused);
            if waits {
                let _ = s.TryPlayAsync().and_then(|o| o.join());
            }
        }
    }
}

/// Pauses what the app of this window plays.
/// Waits for the app, so call it on a thread of its own.
pub fn pause(window: HWND) -> Result<bool> {
    if call::is_on() {
        return Ok(false);
    }
    let Seen::App(p) = behind(window) else { return Ok(false) };
    let ids = ids_of(window, &p);
    let mut any = false;
    for s in playing()? {
        if !s.SourceAppUserModelId().is_ok_and(|id| owns(&id.to_string_lossy(), &p.exe, &ids)) {
            continue;
        }
        any |= s.TryPauseAsync()?.join()?;
    }
    Ok(any)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_player_is_the_app() {
        for (source, exe) in [
            ("Spotify.exe", "spotify.exe"),
            ("Chrome", "chrome.exe"),
            ("Chrome.UserData.Profile1", "chrome.exe"),
            ("MSEdge", "msedge.exe"),
            ("{6D809377-6AF0-444B-8957-A3773F02200E}\\VideoLAN\\VLC\\vlc.exe", "vlc.exe"),
            ("C:\\My Apps\\my.player.exe", "My.Player.exe"),
        ] {
            assert!(owns(source, exe, &[]), "{source}");
        }
        for (source, exe) in [("Chrome", "chromium.exe"), ("ChromeBeta", "chrome.exe"), ("Spotify.exe", "chrome.exe"), ("", "a.exe"), ("a", "")] {
            assert!(!owns(source, exe, &[]), "{source}");
        }
        let id = ["Player_8wek!App".to_owned()];
        assert!(owns("player_8wek!app", "Media.exe", &id) && !owns("Other_8wek!App", "Media.exe", &id));
    }

    /// For looking at one's own computer.
    #[test]
    #[ignore = "needs something that plays"]
    fn what_plays() {
        for s in playing().unwrap() {
            println!("{}", s.SourceAppUserModelId().unwrap().to_string_lossy());
        }
        for w in std::env::var("COUNTLET_WINDOW").iter() {
            let w = HWND(w.parse::<isize>().unwrap() as _);
            let Seen::App(p) = behind(w) else { panic!() };
            println!("window of {}: {:?}, paused {:?}", p.exe, ids_of(w, &p), pause(w));
        }
    }
}
