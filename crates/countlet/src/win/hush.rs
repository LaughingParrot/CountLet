//! Keeps an app at its limit quiet: pauses what it plays, and mutes it if it goes on.
//! Windows remembers a muted app even after CountLet has ended, so the names of these apps are kept in a file
//! until their sound is back.

use super::{
    com::Com,
    audible::{is_audible, runs, sessions, sessions_of},
    media::{self, Stop},
    program::{all, behind, Seen},
};
use countlet_core::replace_file;
use std::{
    collections::{BTreeSet, HashMap},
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
        Media::Audio::{eRender, IAudioSessionControl2, ISimpleAudioVolume},
    },
};

const WHILE_COVERED: Duration = Duration::from_secs(2);
/// While another app is in front.
const IN_THE_BACK: Duration = Duration::from_secs(10);
/// An app that has just started makes its sound a little later.
const UNTIL_FOUND: Duration = Duration::from_secs(1);
/// An app whose window has closed is about to end, or goes on without it.
const LEAVING: Duration = Duration::from_secs(3);
const LAST_WORDS: Duration = Duration::from_millis(500);

/// What there is to do. With nothing in it, the user is away: what played has stopped, and all stays as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scene {
    /// The windows of apps under a pause screen. Websites are left to the browser extension.
    pub covered: Vec<isize>,
    /// Apps that may be used, and that the user can hear now.
    pub open: Vec<String>,
    /// One of the covered windows is in front.
    pub in_front: bool,
}

/// What this needs from Windows.
trait Sound {
    /// Then nothing may be made quiet.
    fn interrupted(&self) -> bool;
    fn exe_of(&self, window: isize) -> Option<String>;
    fn is_shown(&self, window: isize) -> bool;
    fn is_running(&self, exe: &str) -> bool;
    fn pause(&mut self, window: isize);
    fn is_audible(&mut self, exe: &str) -> bool;
    /// True only if at least one previously unmuted session was muted.
    fn mute(&mut self, exe: &str) -> bool;
    /// False if the app has no sound that could be given back.
    fn unmute(&mut self, exe: &str) -> bool;
}

struct Quiet<S> {
    sound: S,
    file: PathBuf,
    muted: Vec<String>,
    scene: Scene,
    /// The apps and windows that were covered.
    covered: Vec<(String, isize)>,
    /// Apps that have their sound back because their window has closed.
    leaving: Vec<String>,
}

impl<S: Sound> Quiet<S> {
    fn new(sound: S, file: PathBuf) -> Self {
        let muted = fs::read_to_string(&file).unwrap_or_default();
        let muted = muted.lines().filter(|l| !l.trim().is_empty()).map(str::to_owned).collect();
        Quiet { sound, file, muted, scene: Scene::default(), covered: Vec::new(), leaving: Vec::new() }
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
        if self.sound.interrupted() {
            self.end();
            self.covered.clear();
            self.leaving.clear();
            return (!self.scene.covered.is_empty() || !self.muted.is_empty()).then_some(WHILE_COVERED);
        }
        let sound = &self.sound;
        let (open, closed): (Vec<_>, _) = std::mem::take(&mut self.covered).into_iter().partition(|(_, w)| sound.is_shown(*w));
        self.covered = open;
        for (exe, _) in closed {
            let goes_on = self.covered.iter().any(|(e, _)| *e == exe);
            // Windows opens an app muted if it ended muted, so its sound comes back while it still runs.
            if !goes_on && self.is_muted(&exe) && self.sound.unmute(&exe) {
                self.leaving.push(exe);
                return Some(LEAVING);
            }
        }
        for exe in std::mem::take(&mut self.leaving) {
            if self.sound.is_running(&exe) {
                self.sound.mute(&exe);
            } else {
                self.forget(&exe);
            }
        }
        let scene = self.scene.clone();
        let mut again = None;
        for window in scene.covered {
            self.sound.pause(window);
            // A call may have begun or the worker may have been stopped meanwhile.
            if self.sound.interrupted() {
                return self.act();
            }
            if let Some(exe) = self.sound.exe_of(window) {
                self.quieten(&exe);
                if !self.covered.iter().any(|(_, w)| *w == window) {
                    self.covered.push((exe, window));
                }
            }
            again = Some(if scene.in_front { WHILE_COVERED } else { IN_THE_BACK });
        }
        for exe in scene.open {
            if self.is_muted(&exe) {
                self.give_back(&exe);
            }
            if self.is_muted(&exe) {
                again = Some(UNTIL_FOUND);
            }
        }
        again
    }

    fn quieten(&mut self, exe: &str) {
        if self.is_muted(exe) || self.sound.is_audible(exe) {
            self.hold(exe);
        }
    }

    /// Mutes it, whether it can be heard just now or not.
    fn hold(&mut self, exe: &str) {
        let new = !self.is_muted(exe);
        if new {
            self.muted.push(exe.to_owned());
            // Without the note, a crash would leave the app without sound.
            if !self.save() {
                self.muted.pop();
                return;
            }
        }
        // An interrupted attempt must not make us unmute the user's own sessions later.
        if !self.sound.mute(exe) && new {
            self.forget(exe);
        }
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
    stop: Stop,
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
    fn interrupted(&self) -> bool {
        self.stop.interrupted()
    }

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
        let _ = media::pause(HWND(window as *mut c_void), &self.stop);
    }

    fn is_audible(&mut self, exe: &str) -> bool {
        is_audible(exe)
    }

    fn mute(&mut self, exe: &str) -> bool {
        if self.stop.interrupted() {
            return false;
        }
        let held = self.held.entry(exe.to_lowercase()).or_default();
        let before = held.len();
        for s in sessions_of(exe).unwrap_or_default() {
            let muted = is_mute(&s);
            if self.stop.interrupted() {
                break;
            }
            if !muted && set_mute(&s, true) {
                held.push(s);
            }
        }
        held.len() > before
    }

    fn unmute(&mut self, exe: &str) -> bool {
        let held = self.held.remove(&exe.to_lowercase()).unwrap_or_default();
        // Windows takes the sound of a closed app back without an error, and yet opens the app muted again.
        let programs = all();
        let lives = |s: &IAudioSessionControl2| unsafe { s.GetProcessId() }.is_ok_and(|pid| programs.contains_key(&pid));
        let mut there: Vec<_> = held.into_iter().filter(lives).collect();
        if there.is_empty() {
            // The app was started again, or CountLet was.
            there = sessions_of(exe).unwrap_or_default();
        }
        there.iter().filter(|s| set_mute(s, false)).count() > 0
    }
}

/// Everything but CountLet is quiet, until `end`. Needs a thread with COM.
pub struct AllQuiet(Quiet<Windows>);

impl AllQuiet {
    /// Also knows what was still muted when an earlier time ended without a word.
    pub fn new(file: PathBuf, stop: Stop) -> AllQuiet {
        AllQuiet(Quiet::new(Windows { stop, ..Default::default() }, file))
    }

    /// Mutes what plays now. Leaves alone what is muted already.
    pub fn quieten(&mut self) {
        if self.0.sound.interrupted() {
            return;
        }
        let programs = all();
        let loud = sessions(eRender).unwrap_or_default().into_iter().filter(|s| runs(s) && !is_mute(s));
        let loud = loud.filter_map(|s| unsafe { s.GetProcessId() }.ok()).filter(|pid| *pid != std::process::id());
        for exe in loud.filter_map(|pid| programs.get(&pid)).map(|p| p.exe.clone()).collect::<BTreeSet<_>>() {
            if self.0.sound.interrupted() {
                break;
            }
            self.0.hold(&exe);
        }
    }

    pub fn end(&mut self) {
        self.0.end();
    }
}

/// Works on a thread of its own, because apps may answer slowly.
pub struct Hush {
    stop: Stop,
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
        let stop = Stop::default();
        let signal = stop.clone();
        let thread = std::thread::Builder::new().name("quiet".into()).spawn(move || {
            let _alive = alive;
            let _com = Com::shared();
            work(Quiet::new(Windows { stop: signal, ..Default::default() }, file), &scenes);
        });
        thread.ok().map(|_| Hush { stop, tell, ended, told: Scene::default() })
    }

    pub fn show(&mut self, scene: Scene) {
        if self.told != scene {
            self.told = scene.clone();
            let _ = self.tell.send(scene);
        }
    }

    /// Gives all sound back.
    pub fn end(self) {
        self.stop.request();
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
        in_call: bool,
        call_comes: bool,
        loud: bool,
        there: bool,
        closed: bool,
        ended: bool,
        mute: Vec<String>,
        paused: Vec<isize>,
    }

    impl Sound for Fake {
        fn interrupted(&self) -> bool {
            self.in_call
        }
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
            self.in_call |= self.call_comes;
        }
        fn is_audible(&mut self, _: &str) -> bool {
            self.loud
        }
        fn mute(&mut self, exe: &str) -> bool {
            if self.interrupted() || self.mute.iter().any(|m| m.eq_ignore_ascii_case(exe)) {
                return false;
            }
            self.mute.push(exe.into());
            true
        }
        fn unmute(&mut self, exe: &str) -> bool {
            self.mute.retain(|m| !m.eq_ignore_ascii_case(exe));
            self.there
        }
    }

    fn quiet(name: &str, loud: bool) -> Quiet<Fake> {
        let dir = crate::scratch::folder(&format!("quiet-{name}"));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("muted.txt");
        Quiet::new(Fake { loud, there: true, ..Default::default() }, file)
    }

    fn see(q: &mut Quiet<Fake>, scene: Scene) -> Option<Duration> {
        q.scene = scene;
        q.act()
    }

    fn covered(windows: &[isize]) -> Scene {
        Scene { covered: windows.into(), open: Vec::new(), in_front: true }
    }

    fn open(exe: &str) -> Scene {
        Scene { open: vec![exe.into()], ..Default::default() }
    }

    #[test]
    fn the_last_scene_counts_and_the_end_gives_every_sound_back() {
        let q = quiet("work", true);
        let file = q.file.clone();
        let (tell, scenes) = channel();
        [covered(&[1]), covered(&[2])].into_iter().for_each(|s| tell.send(s).unwrap());
        drop(tell);
        work(q, &scenes);
        assert!(!file.exists(), "nothing is left to give back");
        // Nothing to do at all.
        let (tell, scenes) = channel();
        drop(tell);
        work(quiet("idle", true), &scenes);
    }

    #[test]
    fn everything_is_heard_in_a_call() {
        let mut q = quiet("call", true);
        see(&mut q, covered(&[1, 2]));
        q.sound.in_call = true;
        q.sound.paused.clear();
        assert_eq!(q.act(), Some(WHILE_COVERED));
        assert!(q.sound.mute.is_empty() && q.sound.paused.is_empty() && !q.file.exists());
        q.sound.in_call = false;
        q.act();
        assert_eq!(q.sound.mute.len(), 2, "quiet again after it, if they are still covered");
    }

    #[test]
    fn a_call_that_begins_while_an_app_is_asked_to_pause_is_heard() {
        let mut q = quiet("asked", true);
        see(&mut q, covered(&[1]));
        assert_eq!(q.sound.mute.len(), 1);
        q.sound.call_comes = true;
        assert_eq!(see(&mut q, covered(&[1, 2])), Some(WHILE_COVERED));
        assert!(q.sound.mute.is_empty() && !q.file.exists());
        assert_eq!(q.sound.paused, [1, 1], "nothing else is asked during the call");
    }

    #[test]
    fn an_app_that_pauses_is_not_muted() {
        let mut q = quiet("pauses", false);
        assert_eq!(see(&mut q, covered(&[1])), Some(WHILE_COVERED));
        assert_eq!(q.sound.paused, [1]);
        assert!(q.sound.mute.is_empty() && !q.file.exists());
    }

    #[test]
    fn an_app_that_goes_on_is_muted_until_it_may_be_used() {
        let mut q = quiet("on", true);
        see(&mut q, covered(&[1]));
        assert_eq!(q.sound.mute, ["App1.exe"]);
        assert_eq!(fs::read_to_string(&q.file).unwrap(), "App1.exe");
        // Working in another app does not bring its sound back.
        assert_eq!(see(&mut q, open("other.exe")), None);
        assert_eq!(see(&mut q, Scene::default()), None);
        assert!(!q.sound.mute.is_empty());
        assert_eq!(see(&mut q, open("app1.exe")), None);
        assert!(q.sound.mute.is_empty() && !q.file.exists());
    }

    #[test]
    fn after_a_crash_the_sound_comes_back() {
        let mut q = quiet("crash", true);
        see(&mut q, covered(&[1]));
        let mut q = Quiet::new(Fake::default(), q.file);
        // The app has no sound yet.
        assert_eq!(see(&mut q, open("App1.exe")), Some(UNTIL_FOUND));
        assert!(q.file.exists());
        q.sound.there = true;
        assert_eq!(q.act(), None);
        assert!(!q.file.exists());
    }

    /// As in a break, which mutes whatever has a sound open.
    #[test]
    fn what_is_held_comes_back_at_the_end() {
        let mut q = quiet("held", false);
        q.hold("a.exe");
        q.hold("a.exe");
        q.hold("b.exe");
        assert_eq!(fs::read_to_string(&q.file).unwrap(), "a.exe\nb.exe");
        q.end();
        assert!(q.sound.mute.is_empty() && !q.file.exists());
    }

    #[test]
    fn a_skipped_mute_leaves_the_users_sound_and_prior_recovery_alone() {
        let mut q = quiet("skipped", false);
        q.sound.mute.push("user.exe".into());
        q.hold("user.exe");
        assert!(!q.file.exists());
        q.hold("held.exe");
        q.sound.in_call = true;
        q.hold("held.exe");
        q.hold("interrupted.exe");
        assert_eq!(fs::read_to_string(&q.file).unwrap(), "held.exe");
        q.end();
        assert_eq!(q.sound.mute, ["user.exe"]);
        assert!(!q.file.exists());
    }

    #[test]
    fn an_app_that_closes_gets_its_sound_back_in_time() {
        let mut q = quiet("closes", true);
        see(&mut q, covered(&[1]));
        q.sound.closed = true;
        assert_eq!(see(&mut q, Scene::default()), Some(LEAVING));
        assert!(q.sound.mute.is_empty() && q.file.exists(), "noted until it is known to have ended");
        q.sound.ended = true;
        assert_eq!(q.act(), None);
        assert!(!q.file.exists());
    }

    #[test]
    fn several_apps_are_quiet_at_once_also_in_the_back() {
        let mut q = quiet("several", true);
        let both = Scene { open: vec!["other.exe".into()], in_front: false, ..covered(&[1, 2]) };
        assert_eq!(see(&mut q, both.clone()), Some(IN_THE_BACK));
        assert_eq!((q.sound.paused.as_slice(), q.sound.mute.len()), (&[1, 2][..], 2));
        // The limit of one of them is lifted, and the user goes there.
        see(&mut q, Scene { open: vec!["App2.exe".into()], ..covered(&[1]) });
        assert!(!q.is_muted("App2.exe") && q.is_muted("App1.exe"));
        q.end();
    }

    #[test]
    fn an_app_that_goes_on_without_its_window_is_muted_again() {
        let mut q = quiet("tray", true);
        see(&mut q, covered(&[1]));
        q.sound.closed = true;
        see(&mut q, open("other.exe"));
        q.act();
        assert_eq!(q.sound.mute, ["App1.exe"]);
        assert!(q.file.exists());
    }

    #[test]
    fn the_end_gives_all_sound_back() {
        let mut q = quiet("end", true);
        see(&mut q, covered(&[1]));
        see(&mut q, covered(&[2]));
        assert_eq!(q.sound.mute.len(), 2);
        q.end();
        assert!(q.sound.mute.is_empty() && !q.file.exists());
    }

    #[test]
    fn nothing_is_muted_that_could_not_be_noted() {
        let mut q = quiet("note", true);
        fs::write(&q.file, "").unwrap();
        q.file = q.file.join("in a file, not a folder");
        see(&mut q, covered(&[1]));
        assert!(q.sound.mute.is_empty() && q.muted.is_empty());
    }
}
