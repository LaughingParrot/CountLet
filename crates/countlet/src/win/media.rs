//! Pauses what one app or website plays, and nothing else. Windows knows which app plays, and the title of it.
//! The title is only compared with that of the browser window, never kept.

use super::program::{behind, Program, Seen};
use windows::{
    core::{Result, HSTRING, PWSTR},
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Sessions,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Win32::{
        Foundation::{ERROR_SUCCESS, HWND, PROPERTYKEY},
        Storage::Packaging::Appx::GetApplicationUserModelId,
        UI::{
            Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow},
            WindowsAndMessaging::GetWindowTextW,
        },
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

/// Whether a browser window shows the page that plays this.
fn is_titled(window: &str, media: &str) -> bool {
    // Browsers put invisible characters into their titles.
    let plain = |t: &str| {
        let words = t.to_lowercase().replace(['\u{200b}', '\u{200e}', '\u{200f}'], "");
        words.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let (window, media) = (plain(window), plain(media));
    // The last part is the name of the browser.
    let end = [" - ", " \u{2013} ", " \u{2014} "].iter().filter_map(|s| window.rfind(s)).max().unwrap_or(window.len());
    let page = &window[..end];
    let whole = |i: usize| {
        let next = page[i + media.len()..].chars().next();
        let before = page[..i].chars().next_back();
        !before.into_iter().chain(next).any(char::is_alphanumeric)
    };
    media.chars().any(char::is_alphanumeric) && page.match_indices(&media).any(|(i, _)| whole(i))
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

fn title_of(window: HWND) -> String {
    let mut text = [0u16; 1024];
    let len = unsafe { GetWindowTextW(window, &mut text) };
    String::from_utf16_lossy(&text[..len.max(0) as usize])
}

fn playing() -> Result<Vec<Session>> {
    let all = Sessions::RequestAsync()?.join()?.GetSessions()?;
    Ok(all.into_iter().filter(|s| s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|s| s == Status::Playing)).collect())
}

/// Pauses what the app of this window plays. For a website, only what belongs to the page in the window.
/// Waits for the app, so call it on a thread of its own.
pub fn pause(window: HWND, site: bool) -> Result<bool> {
    let Seen::App(p) = behind(window) else { return Ok(false) };
    let ids = ids_of(window, &p);
    let mut any = false;
    for s in playing()? {
        if !s.SourceAppUserModelId().is_ok_and(|id| owns(&id.to_string_lossy(), &p.exe, &ids)) {
            continue;
        }
        let titled = || s.TryGetMediaPropertiesAsync()?.join()?.Title();
        if site && !titled().is_ok_and(|t| is_titled(&title_of(window), &t.to_string_lossy())) {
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

    #[test]
    fn the_media_is_of_the_page_in_front() {
        for (window, media) in [
            ("(3) Big film - YouTube - Google Chrome", "Big film"),
            ("Big  film\u{a0}- YouTube - Personal - Microsoft\u{200b} Edge", "big film"),
            ("alpha - Google Chrome", "alpha"),
        ] {
            assert!(is_titled(window, media), "{window}");
        }
        for (window, media) in [
            ("Mail - Google Chrome", "Big film"),
            ("Alphabet - Google Chrome", "alpha"),
            ("Anything - Google Chrome", ""),
            ("Anything - Google Chrome", " - "),
            ("Lists - Google Chrome", "Google Chrome"),
        ] {
            assert!(!is_titled(window, media), "{window}");
        }
    }

    /// For looking at one's own computer. Prints no titles.
    #[test]
    #[ignore = "needs something that plays"]
    fn what_plays() {
        for s in playing().unwrap() {
            let t = s.TryGetMediaPropertiesAsync().unwrap().join().unwrap().Title().unwrap().to_string_lossy();
            println!("{} test page: {}", s.SourceAppUserModelId().unwrap().to_string_lossy(), t.starts_with("Countlet test"));
        }
        for w in std::env::var("COUNTLET_WINDOW").iter() {
            let w = HWND(w.parse::<isize>().unwrap() as _);
            let Seen::App(p) = behind(w) else { panic!() };
            println!("window of {}: {:?}, paused {:?}", p.exe, ids_of(w, &p), pause(w, true));
        }
    }
}
