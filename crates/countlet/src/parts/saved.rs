//! The settings in memory and their file.

use crate::{diag, signal::Signal};
use countlet_core::{
    alerts::Alert,
    health::Problem,
    settings::{set_aside, Settings},
};
use slint::{Timer, TimerMode};
use std::{
    cell::{Cell, RefCell},
    io,
    path::PathBuf,
    rc::Rc,
    time::Duration,
};

/// Quick changes are written once.
const SOON: Duration = Duration::from_millis(500);
const AGAIN: Duration = Duration::from_millis(1500);

pub struct Saved {
    settings: RefCell<Settings>,
    path: PathBuf,
    /// An unreadable file is still in place and must be moved before saving.
    in_the_way: Cell<bool>,
    soon: Timer,
    failures: Cell<u8>,
    /// The settings are different now.
    pub change: Signal,
}

impl Saved {
    pub fn open(path: PathBuf) -> Rc<Saved> {
        let existed = path.exists();
        let (settings, in_the_way) = Settings::load(&path);
        if in_the_way || existed && !path.exists() {
            diag::failed(Problem::SettingsDamaged, i32::from(in_the_way));
        }
        if [&settings.usage.hidden_apps, &settings.usage.hidden_sites].iter().any(|r| !r.faults().is_empty()) {
            diag::failed(Problem::RulesFaulty, 0);
        }
        Rc::new(Saved {
            settings: settings.into(),
            path,
            in_the_way: Cell::new(in_the_way),
            soon: Timer::default(),
            failures: Cell::new(0),
            change: Signal::default(),
        })
    }

    pub fn settings(&self) -> &RefCell<Settings> {
        &self.settings
    }

    /// Where the copy of the user's own sound for this alert is kept.
    pub fn own_sound(&self, a: Alert) -> PathBuf {
        self.path.with_file_name(match a {
            // As earlier versions called it.
            Alert::TimeUp => "own-sound.wav".into(),
            a => format!("own-sound-{}.wav", a.tag()),
        })
    }

    /// Changes the settings, tells about it and saves them.
    pub fn set<T>(self: &Rc<Self>, f: impl FnOnce(&mut Settings) -> T) -> T {
        let answer = f(&mut self.settings.borrow_mut());
        self.changed();
        answer
    }

    /// For changes that were made in several steps.
    pub fn changed(self: &Rc<Self>) {
        self.change.send(());
        self.save();
    }

    /// Saves shortly after the last change.
    pub fn save(self: &Rc<Self>) {
        self.save_after(SOON);
    }

    fn save_after(self: &Rc<Self>, wait: Duration) {
        let me = Rc::downgrade(self);
        self.soon.start(TimerMode::SingleShot, wait, move || {
            if let Some(me) = me.upgrade() {
                me.save_or_say();
            }
        });
    }

    /// Another program may hold the file for a moment, so a failure is tried once more before it is shown.
    fn save_or_say(self: &Rc<Self>) {
        let done = self.save_now();
        self.failures.set(if done.is_ok() { 0 } else { self.failures.get().saturating_add(1) });
        if self.failures.get() == 1 {
            self.save_after(AGAIN);
        } else {
            // A card tells the user. The next change tries again.
            diag::check(Problem::SettingsSave, done);
        }
    }

    pub fn save_now(&self) -> io::Result<()> {
        self.soon.stop();
        if self.in_the_way.get() {
            set_aside(&self.path)?;
            self.in_the_way.set(false);
        }
        self.settings.borrow().save(&self.path)
    }
}
