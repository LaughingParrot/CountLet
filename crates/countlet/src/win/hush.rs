//! Keeps an app at its limit quiet: pauses what it plays, and mutes it if it goes on.
//! Windows remembers a muted app even after Countlet has ended, so the names of these apps are kept in a file
//! until their sound is back.

use super::{
    audible::{is_audible, sessions_of},
    media,
    program::{all, behind, Seen},
};
use countlet_core::replace_file;
use std::{
    collections::HashMap,
    ffi::c_void,
    fs,
    path::{Path, PathBuf},
    sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender},
    time::Duration,
};
use windows::{
    core::Interface,
    Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::IsWindowVisible,
        Media::Audio::{IAudioSessionControl2, ISimpleAudioVolume},
        System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED},
    },
};

const WHILE_COVERED: Duration = Duration::from_secs(2);
/// An app that has just started makes its sound a little later.
const UNTIL_FOUND: Duration = Duration::from_secs(1);
/// An app whose window has closed is about to end, or goes on without it.
const LEAVING: Duration = Duration::from_secs(3);
const LAST_WORDS: Duration = Duration::from_millis(500);

/// What is in front.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scene {
    /// The window of an app under the pause screen. Websites are left to the browser extension.
    Covered(isize),
    /// An app that may be used.
    Open(String),
    Away,
}

/// What this needs from Windows.
trait Sound {
    fn exe_of(&self, window: isize) -> Option<String>;
    fn is_shown(&self, window: isize) -> bool;
    fn is_running(&self, exe: &str) -> bool;
    fn pause(&mut self, window: isize);
    fn is_audible(&mut self, exe: &str) -> bool;
    /// Leaves alone what was muted before.
    fn mute(&mut self, exe: &str);
    /// False if the app has no sound that could be given back.
    fn unmute(&mut self, exe: &str) -> bool;
}

struct Quiet<S> {
    sound: S,
    file: PathBuf,
    muted: Vec<String>,
    scene: Scene,
    /// The app and window that were covered last.
    covered: Option<(String, isize)>,
    /// An app that has its sound back because its window has closed.
    leaving: Option<String>,
}

impl<S: Sound> Quiet<S> {
    fn new(sound: S, file: PathBuf) -> Self {
        let muted = fs::read_to_string(&file).unwrap_or_default();
        let muted = muted.lines().filter(|l| !l.trim().is_empty()).map(str::to_owned).collect();
        Quiet { sound, file, muted, scene: Scene::Away, covered: None, leaving: None }
    }

    fn is_muted(&self, exe: &str) -> bool {
        self.muted.iter().any(|m| m.eq_ignore_ascii_case(exe))
    }

    fn save(&self) -> bool {
        if self.muted.is_empty() {
            return fs::remove_file(&self.file).is_ok() || !self.file.exists();
        }
        replace_file(&self.file, self.muted.join("\n").as_bytes()).is_ok()
    }

    /// Does what the scene asks for. Gives the time until it must be done again.
    fn act(&mut self) -> Option<Duration> {
        let closed = self.covered.take_if(|(_, window)| !self.sound.is_shown(*window));
        if let Some((exe, _)) = closed.filter(|(exe, _)| self.is_muted(exe)) {
            // Windows opens an app muted if it ended muted, so its sound comes back while it still runs.
            self.leaving = self.sound.unmute(&exe).then_some(exe);
            if self.leaving.is_some() {
                return Some(LEAVING);
            }
        }
        if let Some(exe) = self.leaving.take() {
            if self.sound.is_running(&exe) {
                self.sound.mute(&exe);
            } else {
                self.forget(&exe);
            }
        }
        match self.scene.clone() {
            Scene::Covered(window) => {
                self.sound.pause(window);
                if let Some(exe) = self.sound.exe_of(window) {
                    self.quieten(&exe);
                    self.covered = Some((exe, window));
                }
                Some(WHILE_COVERED)
            }
            Scene::Open(exe) if self.is_muted(&exe) => {
                self.give_back(&exe);
                self.is_muted(&exe).then_some(UNTIL_FOUND)
            }
            _ => None,
        }
    }

    fn quieten(&mut self, exe: &str) {
        if !self.is_muted(exe) {
            if !self.sound.is_audible(exe) {
                return;
            }
            self.muted.push(exe.to_owned());
            // Without the note, a crash would leave the app without sound.
            if !self.save() {
                self.muted.pop();
                return;
            }
        }
        self.sound.mute(exe);
    }

    fn give_back(&mut self, exe: &str) {
        if self.sound.unmute(exe) {
            self.forget(exe);
        }
    }

    fn forget(&mut self, exe: &str) {
        self.muted.retain(|m| !m.eq_ignore_ascii_case(exe));
        self.save();
    }

    fn end(&mut self) {
        for exe in self.muted.clone() {
            self.give_back(&exe);
        }
    }
}

#[derive(Default)]
struct Windows {
    /// What was muted here, and nothing that the user has muted.
    held: HashMap<String, Vec<IAudioSessionControl2>>,
}

fn volume(s: &IAudioSessionControl2) -> Option<ISimpleAudioVolume> {
    s.cast().ok()
}

fn is_mute(s: &IAudioSessionControl2) -> bool {
    volume(s).is_some_and(|v| unsafe { v.GetMute() }.is_ok_and(|m| m.as_bool()))
}

fn set_mute(s: &IAudioSessionControl2, on: bool) -> bool {
    volume(s).is_some_and(|v| unsafe { v.SetMute(on, std::ptr::null()) }.is_ok())
}

impl Sound for Windows {
    fn exe_of(&self, window: isize) -> Option<String> {
        match behind(HWND(window as *mut c_void)) {
            Seen::App(p) => Some(p.exe.clone()),
            _ => None,
        }
    }

    fn is_shown(&self, window: isize) -> bool {
        unsafe { IsWindowVisible(HWND(window as *mut c_void)) }.as_bool()
    }

    fn is_running(&self, exe: &str) -> bool {
        all().values().any(|p| p.exe.eq_ignore_ascii_case(exe))
    }

    fn pause(&mut self, window: isize) {
        let _ = media::pause(HWND(window as *mut c_void));
    }

    fn is_audible(&mut self, exe: &str) -> bool {
        is_audible(exe)
    }

    fn mute(&mut self, exe: &str) {
        let held = self.held.entry(exe.to_lowercase()).or_default();
        for s in sessions_of(exe).unwrap_or_default() {
            if !is_mute(&s) && set_mute(&s, true) {
                held.push(s);
            }
        }
    }

    fn unmute(&mut self, exe: &str) -> bool {
        let held = self.held.remove(&exe.to_lowercase()).unwrap_or_default();
        // Windows takes the sound of a closed app back without an error, and yet opens the app muted again.
        let programs = all();
        let lives = |s: &IAudioSessionControl2| unsafe { s.GetProcessId() }.is_ok_and(|pid| programs.contains_key(&pid));
        let mut there: Vec<_> = held.into_iter().filter(lives).collect();
        if there.is_empty() {
            // The app was started again, or Countlet was.
            there = sessions_of(exe).unwrap_or_default();
        }
        there.iter().filter(|s| set_mute(s, false)).count() > 0
    }
}

/// Works on a thread of its own, because apps may answer slowly.
pub struct Hush {
    tell: Sender<Scene>,
    ended: Receiver<()>,
    told: Scene,
}

pub fn file_in(folder: &Path) -> PathBuf {
    folder.join("muted.txt")
}

impl Hush {
    pub fn start(file: PathBuf) -> Option<Hush> {
        let (tell, scenes) = channel();
        let (alive, ended) = channel::<()>();
        let thread = std::thread::Builder::new().name("quiet".into()).spawn(move || {
            let _alive = alive;
            let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
            work(Quiet::new(Windows::default(), file), &scenes);
            if com {
                unsafe { CoUninitialize() };
            }
        });
        thread.ok().map(|_| Hush { tell, ended, told: Scene::Away })
    }

    pub fn show(&mut self, scene: Scene) {
        if self.told != scene {
            self.told = scene.clone();
            let _ = self.tell.send(scene);
        }
    }

    /// Gives all sound back.
    pub fn end(self) {
        drop(self.tell);
        let _ = self.ended.recv_timeout(LAST_WORDS);
    }
}

fn work<S: Sound>(mut q: Quiet<S>, scenes: &Receiver<Scene>) {
    let mut wait = None;
    loop {
        let next = match wait {
            Some(t) => scenes.recv_timeout(t),
            None => scenes.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match next {
            // Only the newest matters.
            Ok(s) => q.scene = scenes.try_iter().last().unwrap_or(s),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return q.end(),
        }
        wait = q.act();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake {
        loud: bool,
        there: bool,
        closed: bool,
        ended: bool,
        mute: Vec<String>,
        paused: Vec<isize>,
    }

    impl Sound for Fake {
        fn exe_of(&self, window: isize) -> Option<String> {
            (window > 0).then(|| format!("App{window}.exe"))
        }
        fn is_shown(&self, _: isize) -> bool {
            !self.closed
        }
        fn is_running(&self, _: &str) -> bool {
            !self.ended
        }
        fn pause(&mut self, window: isize) {
            self.paused.push(window);
        }
        fn is_audible(&mut self, _: &str) -> bool {
            self.loud
        }
        fn mute(&mut self, exe: &str) {
            self.mute.push(exe.into());
        }
        fn unmute(&mut self, exe: &str) -> bool {
            self.mute.retain(|m| !m.eq_ignore_ascii_case(exe));
            self.there
        }
    }

    fn quiet(name: &str, loud: bool) -> Quiet<Fake> {
        let file = std::env::temp_dir().join(format!("countlet-quiet-{name}-{}", std::process::id()));
        let _ = fs::remove_file(&file);
        Quiet::new(Fake { loud, there: true, ..Default::default() }, file)
    }

    fn see(q: &mut Quiet<Fake>, scene: Scene) -> Option<Duration> {
        q.scene = scene;
        q.act()
    }

    const APP: Scene = Scene::Covered(1);

    #[test]
    fn an_app_that_pauses_is_not_muted() {
        let mut q = quiet("pauses", false);
        assert_eq!(see(&mut q, APP), Some(WHILE_COVERED));
        assert_eq!(q.sound.paused, [1]);
        assert!(q.sound.mute.is_empty() && !q.file.exists());
    }

    #[test]
    fn an_app_that_goes_on_is_muted_until_it_may_be_used() {
        let mut q = quiet("on", true);
        see(&mut q, APP);
        assert_eq!(q.sound.mute, ["App1.exe"]);
        assert_eq!(fs::read_to_string(&q.file).unwrap(), "App1.exe");
        // Working in another app does not bring its sound back.
        assert_eq!(see(&mut q, Scene::Open("other.exe".into())), None);
        assert_eq!(see(&mut q, Scene::Away), None);
        assert!(!q.sound.mute.is_empty());
        assert_eq!(see(&mut q, Scene::Open("app1.exe".into())), None);
        assert!(q.sound.mute.is_empty() && !q.file.exists());
    }

    #[test]
    fn after_a_crash_the_sound_comes_back() {
        let mut q = quiet("crash", true);
        see(&mut q, APP);
        let mut q = Quiet::new(Fake::default(), q.file);
        // The app has no sound yet.
        assert_eq!(see(&mut q, Scene::Open("App1.exe".into())), Some(UNTIL_FOUND));
        assert!(q.file.exists());
        q.sound.there = true;
        assert_eq!(q.act(), None);
        assert!(!q.file.exists());
    }

    #[test]
    fn an_app_that_closes_gets_its_sound_back_in_time() {
        let mut q = quiet("closes", true);
        see(&mut q, APP);
        q.sound.closed = true;
        assert_eq!(see(&mut q, Scene::Away), Some(LEAVING));
        assert!(q.sound.mute.is_empty() && q.file.exists(), "noted until it is known to have ended");
        q.sound.ended = true;
        assert_eq!(q.act(), None);
        assert!(!q.file.exists());
    }

    #[test]
    fn an_app_that_goes_on_without_its_window_is_muted_again() {
        let mut q = quiet("tray", true);
        see(&mut q, APP);
        q.sound.closed = true;
        see(&mut q, Scene::Open("other.exe".into()));
        q.act();
        assert_eq!(q.sound.mute, ["App1.exe"]);
        assert!(q.file.exists());
    }

    #[test]
    fn the_end_gives_all_sound_back() {
        let mut q = quiet("end", true);
        see(&mut q, APP);
        see(&mut q, Scene::Covered(2));
        assert_eq!(q.sound.mute.len(), 2);
        q.end();
        assert!(q.sound.mute.is_empty() && !q.file.exists());
    }

    #[test]
    fn nothing_is_muted_that_could_not_be_noted() {
        let mut q = quiet("note", true);
        fs::write(&q.file, "").unwrap();
        q.file = q.file.join("in a file, not a folder");
        see(&mut q, APP);
        assert!(q.sound.mute.is_empty() && q.muted.is_empty());
    }
}
