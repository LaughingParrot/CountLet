//! Whether the user is in a call. Everything that covers the screen or cuts sound asks here first.
//! It never opens a microphone or a camera, and never listens or looks: Windows tells which apps use one, and which
//! play sound.
//! A thread waits for the news of Windows and does nothing in between.

use super::{audible::{owner, runs}, camera::Camera, clock, com::Com, program::{self, all}};
use crate::diag;
use countlet_core::{call::{Calls, Signs}, health::Problem};
use std::{
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
        mpsc::{channel, Receiver, RecvTimeoutError, Sender},
        Mutex, PoisonError,
    },
    thread::{sleep, Builder},
    time::{Duration, Instant},
};
use windows::{
    core::{implement, Interface, Ref, Result, BOOL, GUID, PCWSTR},
    Win32::{
        Foundation::PROPERTYKEY,
        Media::Audio::{
            eCapture, eRender, AudioSessionDisconnectReason, AudioSessionState, AudioSessionStateExpired, EDataFlow, ERole,
            Endpoints::IAudioMeterInformation, IAudioSessionControl, IAudioSessionControl2, IAudioSessionEvents,
            IAudioSessionEvents_Impl, IAudioSessionManager2, IAudioSessionNotification, IAudioSessionNotification_Impl,
            IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl, MMDeviceEnumerator, DEVICE_STATE,
            DEVICE_STATE_ACTIVE,
        },
        System::Com::{CoCreateInstance, CLSCTX_ALL},
    },
};

/// Several changes come together.
const TOGETHER: Duration = Duration::from_millis(40);
/// While something is covered or quiet, a missed change must not matter for long.
const WHILE_COVERED: Duration = Duration::from_secs(5);
/// Windows may still be starting its sound. Until then an answer without any sign is only a guess.
const GUESS: Duration = Duration::from_secs(15);

/// Before the first look it counts as a call, so nothing is ever covered by mistake.
static ON: AtomicBool = AtomicBool::new(!cfg!(test));
/// It has looked, so the answer is more than a guess.
static LOOKED: AtomicBool = AtomicBool::new(cfg!(test));
/// So many things cover something now.
static COVERS: AtomicUsize = AtomicUsize::new(0);
static ASKED: Mutex<Asked> = Mutex::new(Asked { apps: Vec::new(), site: false, news: None });

/// What the rest of CountLet tells the thread.
struct Asked {
    /// The apps that the user calls with, in lower case.
    apps: Vec<String>,
    /// A website that the user calls with can be heard.
    site: bool,
    news: Option<Sender<News>>,
}

enum News {
    /// An app has begun or stopped to use sound or a camera.
    Changed,
    /// There is a new device or a new user of one.
    Anew,
    Said(bool),
}

fn asked<T>(f: impl FnOnce(&mut Asked) -> T) -> T {
    f(&mut ASKED.lock().unwrap_or_else(PoisonError::into_inner))
}

fn tell(n: News) {
    asked(|a| a.news.as_ref().map(|s| s.send(n)));
}

/// `changed` is told on the thread of this whenever a call begins or ends.
pub fn start(changed: impl Fn(bool) + Send + 'static) {
    pretend!(|_d| drop(changed));
    let (send, news) = channel();
    asked(|a| a.news = Some(send.clone()));
    let thread = Builder::new().name("calls".into()).spawn(move || {
        let _com = Com::shared();
        watch(&send, &news, changed);
    });
    if let Err(e) = thread {
        LOOKED.store(true, SeqCst);
        diag::failed(Problem::CallsWatch, e.raw_os_error().unwrap_or(-1));
    }
}

pub fn is_on() -> bool {
    pretend!(|d| d.in_call.get());
    ON.load(SeqCst)
}

/// The same, but nothing before the first look.
pub fn known() -> Option<bool> {
    // In this order, because `ON` is stored first.
    let looked = LOOKED.load(SeqCst);
    let on = is_on();
    looked.then_some(on)
}

/// The apps that the user calls with, in lower case.
pub fn set_apps(apps: Vec<String>) {
    if asked(|a| std::mem::replace(&mut a.apps, apps.clone()) != apps) {
        tell(News::Anew);
    }
}

/// The browser extension says whether a website that the user calls with can be heard.
pub fn set_site(on: bool) {
    pretend!(|d| {
        if d.in_call.replace(on) != on {
            super::hub::tell(super::hub::News::Call(on));
        }
    });
    if asked(|a| std::mem::replace(&mut a.site, on) != on) {
        tell(News::Changed);
    }
}

/// The user knows better.
pub fn say(on: bool) {
    pretend!(|d| {
        d.in_call.set(on);
        super::hub::tell(super::hub::News::Call(on));
    });
    tell(News::Said(on));
}

/// Something is covered as long as this lives.
pub struct Covering(());

impl Covering {
    pub fn new() -> Covering {
        if COVERS.fetch_add(1, SeqCst) == 0 {
            tell(News::Changed);
        }
        Covering(())
    }
}

impl Drop for Covering {
    fn drop(&mut self) {
        COVERS.fetch_sub(1, SeqCst);
    }
}

fn watch(send: &Sender<News>, news: &Receiver<News>, changed: impl Fn(bool)) {
    let begun = Instant::now();
    let mut calls = Calls::default();
    let mut eyes = Eyes::open(send);
    let (mut ears, mut opened) = (None::<Ears>, Instant::now());
    let mut anew = true;
    loop {
        if anew || ears.is_none() {
            // The old ones go first, so that nothing is told twice.
            drop(ears.take());
            opened = Instant::now();
            ears = Ears::open(send).inspect_err(|e| diag::failed(Problem::CallsWatch, e.code().0)).ok();
            if ears.is_some() {
                diag::works(Problem::CallsWatch);
            }
        }
        let (apps, site) = asked(|a| (a.apps.clone(), a.site));
        let mut signs = ears.as_ref().map(|e| e.signs(&apps, site));
        let filmed = eyes.apps();
        if !filmed.is_empty() {
            // This also counts on a computer without sound.
            signs.get_or_insert_default().using.extend_from_slice(filmed);
        }
        let on = calls.look(clock::now().as_millis() as i64, signs.as_ref());
        let new = ON.swap(on, SeqCst) != on;
        if signs.is_some() || !on || begun.elapsed() >= GUESS {
            LOOKED.store(true, SeqCst);
        }
        if new {
            changed(on);
        }
        let covered = COVERS.load(SeqCst) > 0;
        let next = calls.next(signs.as_ref()).map(|ms| Duration::from_millis(ms as u64));
        let next = next.into_iter().chain(covered.then_some(WHILE_COVERED)).min();
        let first = match next {
            Some(t) => news.recv_timeout(t),
            None => news.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        anew = covered && opened.elapsed() >= WHILE_COVERED;
        let first = match first {
            Ok(n) => n,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        sleep(TOGETHER);
        for n in std::iter::once(first).chain(news.try_iter()) {
            match n {
                News::Changed => {}
                News::Anew => anew = true,
                News::Said(on) => calls.say(on, clock::now().as_millis() as i64, signs.as_ref()),
            }
        }
    }
}

/// The apps that use a camera.
struct Eyes {
    /// Nothing if Windows cannot tell. The other signs still work then.
    camera: Option<Camera>,
    users: Vec<u32>,
    /// Their names, which take a look at all programs.
    apps: Vec<String>,
}

impl Eyes {
    fn open(news: &Sender<News>) -> Eyes {
        let news = Mutex::new(news.clone());
        let camera = Camera::watch(move || drop(news.lock().unwrap_or_else(PoisonError::into_inner).send(News::Changed)));
        Eyes { camera: camera.ok(), users: Vec::new(), apps: Vec::new() }
    }

    fn apps(&mut self) -> &[String] {
        let now = self.camera.as_ref().map(Camera::users).unwrap_or_default();
        if now != self.users {
            self.apps = if now.is_empty() { Vec::new() } else { names(&now) };
            self.users = now;
        }
        &self.apps
    }
}

/// The apps of programs, by their file names in lower case. Even an unknown one counts.
fn names(pids: &[u32]) -> Vec<String> {
    let programs = if pids.is_empty() { Default::default() } else { all() };
    let name = |pid: &u32| owner(*pid, &programs, &program::place).unwrap_or_else(|| format!("?{pid}")).to_lowercase();
    pids.iter().map(name).collect()
}

/// One use of a speaker or a microphone.
struct Use {
    session: IAudioSessionControl2,
    /// The file name of its app in lower case.
    app: String,
    mic: bool,
    events: IAudioSessionEvents,
}

/// Hears of every change, as long as it lives.
struct Ears {
    devices: IMMDeviceEnumerator,
    on_device: IMMNotificationClient,
    managers: Vec<(IAudioSessionManager2, IAudioSessionNotification)>,
    uses: Vec<Use>,
}

impl Ears {
    fn open(news: &Sender<News>) -> Result<Ears> {
        let devices: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }?;
        let on_device = Teller(news.clone()).into();
        unsafe { devices.RegisterEndpointNotificationCallback(&on_device) }?;
        let mut ears = Ears { devices, on_device, managers: Vec::new(), uses: Vec::new() };
        for (way, mic) in [(eCapture, true), (eRender, false)] {
            unsafe { ears.add(way, mic, news) }?;
        }
        let pids: Vec<_> = ears.uses.iter().map(|u| unsafe { u.session.GetProcessId() }.unwrap_or_default()).collect();
        for (u, app) in ears.uses.iter_mut().zip(names(&pids)) {
            u.app = app;
        }
        Ok(ears)
    }

    unsafe fn add(&mut self, way: EDataFlow, mic: bool, news: &Sender<News>) -> Result<()> {
        let devices = self.devices.EnumAudioEndpoints(way, DEVICE_STATE_ACTIVE)?;
        for d in 0..devices.GetCount()? {
            // One broken device must not hide the others.
            let Ok(manager) = devices.Item(d).and_then(|d| d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)) else {
                continue;
            };
            let created: IAudioSessionNotification = Teller(news.clone()).into();
            let told = manager.RegisterSessionNotification(&created).is_ok();
            // Windows tells of new ones only after the list was asked for.
            let list = manager.GetSessionEnumerator();
            if told {
                self.managers.push((manager, created));
            }
            let Ok(list) = list else { continue };
            for i in 0..list.GetCount().unwrap_or(0) {
                let Ok(session) = list.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
                if session.GetState().is_ok_and(|s| s == AudioSessionStateExpired) || session.GetProcessId() == Ok(0) {
                    continue;
                }
                let events: IAudioSessionEvents = Teller(news.clone()).into();
                let _ = session.RegisterAudioSessionNotification(&events);
                self.uses.push(Use { session, app: String::new(), mic, events });
            }
        }
        Ok(())
    }

    fn signs(&self, listed: &[String], site: bool) -> Signs {
        let running: Vec<_> = self.uses.iter().filter(|u| runs(&u.session)).collect();
        let names = |mic: bool| {
            let mut all: Vec<_> = running.iter().filter(|u| u.mic == mic).map(|u| u.app.clone()).collect();
            all.sort();
            all.dedup();
            all
        };
        let mut heard = None;
        for u in running.iter().filter(|u| !u.mic && listed.contains(&u.app)) {
            let level = u.session.cast::<IAudioMeterInformation>().and_then(|m| unsafe { m.GetPeakValue() });
            heard = Some(heard == Some(true) || level.is_ok_and(|l| l > 0.0));
        }
        Signs { using: names(true), sound: names(false), heard, site }
    }
}

impl Drop for Ears {
    fn drop(&mut self) {
        unsafe {
            for u in &self.uses {
                let _ = u.session.UnregisterAudioSessionNotification(&u.events);
            }
            for (manager, created) in &self.managers {
                let _ = manager.UnregisterSessionNotification(created);
            }
            let _ = self.devices.UnregisterEndpointNotificationCallback(&self.on_device);
        }
    }
}

/// Passes on that something has changed. Windows must not be kept waiting, so it does nothing else.
#[implement(IAudioSessionNotification, IAudioSessionEvents, IMMNotificationClient)]
struct Teller(Sender<News>);

impl Teller {
    fn tell(&self, n: News) -> Result<()> {
        let _ = self.0.send(n);
        Ok(())
    }
}

#[allow(non_snake_case)]
impl IAudioSessionNotification_Impl for Teller_Impl {
    fn OnSessionCreated(&self, _: Ref<IAudioSessionControl>) -> Result<()> {
        self.tell(News::Anew)
    }
}

#[allow(non_snake_case)]
impl IAudioSessionEvents_Impl for Teller_Impl {
    fn OnDisplayNameChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnIconPathChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnSimpleVolumeChanged(&self, _: f32, _: BOOL, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnChannelVolumeChanged(&self, _: u32, _: *const f32, _: u32, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnGroupingParamChanged(&self, _: *const GUID, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnStateChanged(&self, _: AudioSessionState) -> Result<()> {
        self.tell(News::Changed)
    }
    fn OnSessionDisconnected(&self, _: AudioSessionDisconnectReason) -> Result<()> {
        self.tell(News::Anew)
    }
}

#[allow(non_snake_case)]
impl IMMNotificationClient_Impl for Teller_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        self.tell(News::Anew)
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        self.tell(News::Anew)
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        self.tell(News::Anew)
    }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::{
        Media::Audio::{eConsole, IAudioClient, AUDCLNT_SHAREMODE_SHARED},
        System::Com::CoTaskMemFree,
    };

    fn com() {
        let _com = Com::shared();
    }

    /// Also on a computer without a microphone or without sound.
    #[test]
    fn asking_never_fails() {
        com();
        let (send, _news) = channel();
        if let Ok(e) = Ears::open(&send) {
            e.signs(&[], false);
        }
    }

    #[test]
    fn an_app_with_a_camera_is_named_once_for_each_change() {
        com();
        let me = std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy().to_lowercase();
        assert_eq!(names(&[]), [""; 0]);
        let found = names(&[std::process::id(), u32::MAX]);
        assert!(!found[0].is_empty() && !found[0].starts_with('?'), "{me} works for {}", found[0]);
        assert_eq!(found[1], format!("?{}", u32::MAX));
        // Without a camera to ask, there is nobody.
        let mut eyes = Eyes { camera: None, users: vec![1], apps: vec!["old.exe".into()] };
        assert!(eyes.apps().is_empty());
    }

    /// Only a real microphone tells whether this works.
    #[test]
    #[ignore = "opens the microphone, but reads no sound from it"]
    fn a_microphone_in_use_is_told() {
        com();
        let (send, news) = channel();
        let me = std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy().to_lowercase();
        let told = |n: Receiver<News>| (n.recv_timeout(Duration::from_secs(3)).is_ok(), n);
        let mut ears = Ears::open(&send).unwrap();
        assert!(!ears.signs(&[], false).using.contains(&me));
        unsafe {
            let microphone = ears.devices.GetDefaultAudioEndpoint(eCapture, eConsole).unwrap();
            let stream: IAudioClient = microphone.Activate(CLSCTX_ALL, None).unwrap();
            let format = stream.GetMixFormat().unwrap();
            stream.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 10_000_000, 0, format, None).unwrap();
            CoTaskMemFree(Some(format.cast()));
            stream.Start().unwrap();
            let (heard, news) = told(news);
            assert!(heard, "its beginning is told");
            drop(ears);
            ears = Ears::open(&send).unwrap();
            assert!(ears.signs(&[], false).using.contains(&me), "{:?}", ears.signs(&[], false).using);
            sleep(Duration::from_millis(300));
            news.try_iter().for_each(drop);
            stream.Stop().unwrap();
            assert!(told(news).0, "and its end");
            assert!(!ears.signs(&[], false).using.contains(&me));
        }
    }
}
