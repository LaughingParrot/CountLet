//! Pauses what one app plays, and nothing else. Windows knows which app plays. What it plays is not looked at.

use super::{call, program::{behind, Program, Seen}};
use std::{
    sync::{atomic::{AtomicBool, Ordering}, Arc},
    thread::sleep,
    time::{Duration, Instant},
};
use windows::{
    core::{Result, RuntimeType, HSTRING, PWSTR},
    Foundation::{AsyncStatus, IAsyncOperation},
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

/// A player that hangs would answer never, and what is muted must be heard again when a call begins.
const PATIENCE: Duration = Duration::from_secs(2);
/// CountLet waits a little longer than this when it closes, see `calm`.
const LAST_REQUESTS: Duration = Duration::from_millis(500);
const GLANCE: Duration = Duration::from_millis(20);

/// Each worker can end its own waits without affecting another worker.
#[derive(Clone, Default)]
pub struct Stop(Arc<AtomicBool>);

impl Stop {
    pub fn request(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn interrupted(&self) -> bool {
        self.0.load(Ordering::Relaxed) || call::is_on()
    }
}

/// Waits until it is `done`, a call begins, or the worker ends.
fn in_time(most: Duration, done: impl Fn() -> bool, interrupted: impl Fn() -> bool) -> bool {
    let start = Instant::now();
    while !done() {
        if interrupted() || start.elapsed() >= most {
            return false;
        }
        sleep(GLANCE);
    }
    true
}

/// The answer, or nothing if it does not come in time.
fn answer<T: RuntimeType + 'static>(asked: Result<IAsyncOperation<T>>, stop: &Stop) -> Result<Option<T>> {
    let asked = asked?;
    let done = || asked.Status() != Ok(AsyncStatus::Started);
    in_time(PATIENCE, done, || stop.interrupted()).then(|| asked.GetResults()).transpose()
}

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

fn playing(stop: &Stop) -> Result<Vec<Session>> {
    let Some(all) = answer(Sessions::RequestAsync(), stop)? else { return Ok(Vec::new()) };
    let all = all.GetSessions()?;
    let players = all.into_iter().take_while(|_| !stop.interrupted());
    Ok(players.filter(|s| s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|s| s == Status::Playing)).collect())
}

/// What was paused, so that exactly that can go on later.
#[derive(Default)]
pub struct Paused(Vec<Session>);

impl Paused {
    /// Pauses everything that plays now. Waits for the apps, but not for long and not during a call.
    pub fn pause_all(&mut self, stop: &Stop) {
        if stop.interrupted() {
            return;
        }
        for s in playing(stop).unwrap_or_default() {
            if stop.interrupted() {
                return;
            }
            match answer(s.TryPauseAsync(), stop) {
                Ok(Some(true)) => self.0.push(s),
                // It may still pause later, and then it must go on after the break. It is asked again and again, but noted once.
                Ok(None) if !self.knows(&s) => self.0.push(s),
                _ => {}
            }
        }
    }

    fn knows(&self, s: &Session) -> bool {
        let id = s.SourceAppUserModelId();
        id.is_ok() && self.0.iter().any(|p| p.SourceAppUserModelId() == id)
    }

    /// Lets it go on, unless the user has done something else with it meanwhile.
    pub fn resume(&mut self) {
        let mut asked = Vec::new();
        for s in self.0.drain(..) {
            if call::is_on() {
                break;
            }
            let waits = s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()) == Ok(Status::Paused);
            if waits && !call::is_on() {
                asked.extend(s.TryPlayAsync());
            }
        }
        // All are asked first, so a slow player holds up no other. If CountLet closes now, the requests still get there.
        in_time(LAST_REQUESTS, || asked.iter().all(|a| a.Status() != Ok(AsyncStatus::Started)), call::is_on);
    }
}

/// Pauses what the app of this window plays.
/// Waits for the app for a moment, so call it on a thread of its own.
pub fn pause(window: HWND, stop: &Stop) -> Result<bool> {
    if stop.interrupted() {
        return Ok(false);
    }
    let Seen::App(p) = behind(window) else { return Ok(false) };
    let ids = ids_of(window, &p);
    let mut any = false;
    for s in playing(stop)?.into_iter().take_while(|_| !stop.interrupted()) {
        if !s.SourceAppUserModelId().is_ok_and(|id| owns(&id.to_string_lossy(), &p.exe, &ids)) {
            continue;
        }
        if stop.interrupted() {
            break;
        }
        any |= answer(s.TryPauseAsync(), stop)?.unwrap_or(false);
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
    fn a_player_that_hangs_is_not_waited_for() {
        let (short, long) = (Duration::from_millis(60), Duration::from_secs(60));
        assert!(in_time(long, || true, || true), "an answer that is there counts");
        assert!(!in_time(short, || false, || false));
        let start = Instant::now();
        assert!(!in_time(long, || false, || start.elapsed() > short), "a call ends the waiting at once");
        assert!(start.elapsed() < long / 2);
        let start = Instant::now();
        assert!(in_time(long, || start.elapsed() > short, || false));
    }

    #[test]
    fn ending_a_worker_interrupts_a_pending_player() {
        let stop = Stop::default();
        let worker = stop.clone();
        let polls = std::cell::Cell::new(0);
        let pending = || {
            polls.set(polls.get() + 1);
            if polls.get() == 2 {
                stop.request();
            }
            polls.get() > 2
        };
        assert!(!in_time(PATIENCE, pending, || worker.interrupted()));
        assert_eq!(polls.get(), 2);
    }

    /// For looking at one's own computer.
    #[test]
    #[ignore = "needs something that plays"]
    fn what_plays() {
        let stop = Stop::default();
        for s in playing(&stop).unwrap() {
            println!("{}", s.SourceAppUserModelId().unwrap().to_string_lossy());
        }
        for w in std::env::var("COUNTLET_WINDOW").iter() {
            let w = HWND(w.parse::<isize>().unwrap() as _);
            let Seen::App(p) = behind(w) else { panic!() };
            println!("window of {}: {:?}, paused {:?}", p.exe, ids_of(w, &p), pause(w, &stop));
        }
    }
}
