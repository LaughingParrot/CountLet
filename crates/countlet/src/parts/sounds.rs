//! The sounds of the alerts: which one belongs to which alert, and listening to one.

use super::saved::Saved;
use crate::{
    signal::Signal,
    win::{
        call, clock, own_sound,
        sound::{self, Long},
    },
};
use countlet_core::{alerts::Alert, settings::OWN_SOUND, tones::Tone};
use slint::{Timer, TimerMode};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    time::Duration,
};
use windows::Win32::Foundation::HWND;

/// A sound that is not repeated ends after this, however long its file is.
const LONGEST: Duration = Duration::from_secs(10);

/// The sound, the user's file and the volume.
type Heard = (Option<String>, Option<String>, u8);

pub struct Sounds {
    saved: Rc<Saved>,
    /// File names of the Windows sounds with the names to show. Read when they are first needed.
    windows: RefCell<Vec<(String, String)>>,
    trying: Cell<Option<Alert>>,
    /// The alert that was heard last.
    rings: Cell<Option<Alert>>,
    end: Timer,
    /// Until when that rings, and how it was chosen.
    ringing: RefCell<Option<(Duration, Heard)>>,
    /// The window for choosing a file is open, or its file is being read.
    choosing: Cell<Option<Alert>>,
    /// Whether one is being listened to has changed.
    pub trying_changed: Signal,
}

impl Sounds {
    pub fn new(saved: Rc<Saved>) -> Rc<Self> {
        Rc::new(Sounds {
            saved,
            windows: RefCell::default(),
            trying: Cell::default(),
            rings: Cell::default(),
            end: Timer::default(),
            ringing: RefCell::default(),
            choosing: Cell::default(),
            trying_changed: Signal::default(),
        })
    }

    /// The sounds of Windows, as (file name, name).
    pub fn of_windows(&self) -> Vec<(String, String)> {
        let mut all = self.windows.borrow_mut();
        if all.is_empty() {
            *all = sound::list();
        }
        all.clone()
    }

    /// "Soft chime", the name of the user's file, or "None".
    pub fn name(&self, a: Alert) -> String {
        let s = self.saved.settings().borrow();
        let look = s.alerts.of(a);
        match look.sound.as_deref() {
            None => "None".into(),
            Some(OWN_SOUND) => look.own.clone().unwrap_or_default(),
            Some(id) => Tone::find(id).map_or_else(|| sound::label(id), |t| t.name().into()),
        }
    }

    /// The user's file for this alert. Earlier versions had one for all.
    fn own(&self, a: Alert) -> PathBuf {
        let own = self.saved.own_sound(a);
        if own.is_file() { own } else { self.saved.own_sound(Alert::TimeUp) }
    }

    /// Lets the user choose a file for this alert.
    pub fn choose_own(&self, owner: HWND, a: Alert) {
        if self.choosing.get().is_some() {
            return;
        }
        // The copy may be playing, and could not be replaced then.
        self.silence();
        self.choosing.set(own_sound::choose(owner, self.saved.own_sound(a)).then_some(a));
    }

    /// The window for choosing has closed. Gives the alert for which it was open.
    pub fn chosen(&self) -> Option<Alert> {
        self.choosing.take()
    }

    fn play(&self, a: Alert, repeat: Option<Duration>) -> Option<Duration> {
        let s = self.saved.settings().borrow();
        let sound = s.alerts.of(a).sound.as_ref()?;
        let long = repeat.map_or(Long::Once(LONGEST), Long::Repeated);
        Some(sound::play(sound, &self.own(a), long, s.alerts.volume))
    }

    /// The alert itself, for as long as the user has chosen. In a call every alert is only seen.
    pub fn ring(&self, a: Alert) {
        if call::is_on() {
            return;
        }
        self.stop_trying();
        let long = self.saved.settings().borrow().alerts.of(a).ring();
        if let Some(time) = self.play(a, long) {
            self.rings.set(Some(a));
            self.ringing.replace(Some((clock::now() + long.unwrap_or(time), self.heard(a))));
        }
    }

    fn heard(&self, a: Alert) -> Heard {
        let s = self.saved.settings().borrow();
        let look = s.alerts.of(a);
        (look.sound.clone(), look.own.clone(), s.alerts.volume)
    }

    /// Another volume or sound counts at once, also for an alert that is ringing.
    pub fn follow_settings(&self) {
        let Some(a) = self.rings.get().filter(|_| !self.is_trying()) else { return };
        let Some((until, was)) = self.ringing.borrow().clone() else { return };
        let left = until.saturating_sub(clock::now());
        let heard = self.heard(a);
        if left.is_zero() || heard == was {
            return;
        }
        sound::stop();
        let long = self.saved.settings().borrow().alerts.of(a).ring().map(|_| left);
        if self.play(a, long).is_some() {
            self.ringing.replace(Some((until, heard)));
        }
    }

    /// The user has answered this alert. Another one goes on.
    pub fn end(&self, a: Alert) {
        if self.rings.get() == Some(a) {
            self.rings.take();
            self.end_ringing();
        }
    }

    /// Lets the user hear the sound of an alert once.
    pub fn try_out(self: &Rc<Self>, a: Alert) {
        self.silence();
        let Some(time) = self.play(a, None) else { return };
        let me = Rc::downgrade(self);
        self.end.start(TimerMode::SingleShot, time, move || {
            if let Some(me) = me.upgrade() {
                me.stop_trying();
            }
        });
        self.trying.set(Some(a));
        self.trying_changed.send(());
    }

    pub fn is_trying(&self) -> bool {
        self.trying.get().is_some()
    }

    fn stop_trying(&self) {
        self.end.stop();
        if self.trying.take().is_some() {
            self.trying_changed.send(());
        }
    }

    /// Stops whatever can be heard.
    pub fn silence(&self) {
        sound::stop();
        self.ringing.take();
        self.stop_trying();
    }

    /// An alert falls silent. What the user listens to goes on.
    pub fn end_ringing(&self) {
        if !self.is_trying() {
            self.ringing.take();
            sound::stop();
        }
    }

    /// A real alert that is sounding goes on.
    pub fn end_trying(&self) {
        if self.is_trying() {
            self.silence();
        }
    }
}
