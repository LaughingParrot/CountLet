//! Usage tracking as the interface sees it: makes the recording follow the settings, and asks for what was recorded.

use crate::{
    diag,
    parts::{message::Speaker, saved::Saved, tray_icon::TrayIcon},
    signal::Me,
    usage::{figures::Reach, AppRow, Ask, Report, Usage},
    win::{clock, hub::{self, News}, link},
};
use countlet_core::{
    care::Reply,
    health::Problem,
    log::What,
    settings::{HealthSettings, UsageSettings},
    usage::Ended,
};
use slint::{Timer, TimerMode};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    time::Duration,
};

/// What usage tracking has told last, for all pages.
#[derive(Default)]
pub struct Known {
    pub apps: RefCell<Vec<AppRow>>,
    pub sites: RefCell<Vec<String>>,
    /// The file names of the browsers whose extension is connected.
    pub browsers: RefCell<Vec<String>>,
    pub trouble: Cell<&'static str>,
}

impl Known {
    pub fn take(&self, r: &Report) {
        match r {
            Report::Apps(rows) => drop(self.apps.replace(rows.clone())),
            Report::Sites(names) => drop(self.sites.replace(names.clone())),
            Report::Browsers(exes) => drop(self.browsers.replace(exes.clone())),
            Report::Trouble(why) => self.trouble.set(why.unwrap_or_default()),
            _ => {}
        }
    }
}

pub struct Tracking {
    me: Me<Tracking>,
    pub known: Known,
    usage: RefCell<Usage<fn(Report)>>,
    saved: Rc<Saved>,
    tray: Rc<TrayIcon>,
    speaker: Rc<dyn Speaker>,
    /// Runs when a pause may be over.
    pause_end: Timer,
    /// Whether browsers were told where Countlet is.
    linked: Cell<Option<bool>>,
}

impl Tracking {
    pub fn new(path: PathBuf, saved: Rc<Saved>, tray: Rc<TrayIcon>, speaker: Rc<dyn Speaker>) -> Rc<Self> {
        let usage = Usage::new(path, (|r| hub::tell(News::Usage(r))) as fn(Report));
        Rc::new_cyclic(|me| Tracking {
            me: Me::new(me),
            known: Known::default(),
            usage: usage.into(),
            saved,
            tray,
            speaker,
            pause_end: Timer::default(),
            linked: Cell::new(None),
        })
    }

    pub fn is_on(&self) -> bool {
        self.saved.settings().borrow().usage.on
    }

    // ---- What the settings say ----

    /// Makes the recording follow the settings.
    pub fn sync(&self) {
        let now = clock::utc();
        let (u, health) = {
            let mut s = self.saved.settings().borrow_mut();
            if s.usage.paused_until.is_some() && !s.usage.is_paused(now) {
                s.usage.paused_until = None;
            }
            (s.usage.clone(), s.health.clone())
        };
        self.usage.borrow_mut().set(&u, now);
        self.usage.borrow().care(&health);
        self.tray.set_tip(match (u.on, u.is_paused(now)) {
            (false, _) => "Countlet",
            (true, true) => "Countlet: usage tracking paused",
            (true, false) => "Countlet: tracking usage",
        });
        self.link_browsers(u.needs_browsers());
        match u.paused_until.filter(|_| u.on) {
            Some(until) => {
                // The clock can be changed meanwhile, so it looks again at least every minute.
                let wait = Duration::from_millis((until - now).clamp(100, 60_000) as u64);
                self.pause_end.start(TimerMode::SingleShot, wait, self.me.call(Tracking::check_pause));
            }
            None => self.pause_end.stop(),
        }
    }

    pub fn check_pause(&self) {
        let is_paused = || {
            let u = &self.saved.settings().borrow().usage;
            u.on && u.paused_until.is_some()
        };
        if is_paused() {
            self.sync();
            if !is_paused() {
                self.saved.changed();
            }
        }
    }

    pub fn change(&self, change: impl FnOnce(&mut UsageSettings)) {
        let was = self.is_on();
        {
            let mut s = self.saved.settings().borrow_mut();
            change(&mut s.usage);
            if !s.usage.on {
                // Nothing knows any more how long an app was used.
                (s.health.on, s.health.sleep.on) = (false, false);
            }
        }
        let on = self.is_on();
        if on != was {
            diag::note(if on { What::TrackingOn } else { What::TrackingOff });
        }
        self.sync();
        self.saved.changed();
    }

    /// Changes the reminders, limits or the sleep schedule.
    pub fn change_care(&self, change: impl FnOnce(&mut HealthSettings)) {
        change(&mut self.saved.settings().borrow_mut().health);
        let h = self.saved.settings().borrow().health.clone();
        self.usage.borrow().care(&h);
        self.saved.changed();
    }

    /// No limit until midnight, or the usual one again.
    pub fn set_free(&self, site: bool, name: &str, free: bool) {
        self.change_care(|h| {
            for l in h.limits.iter_mut().filter(|l| l.site == site && l.name == name) {
                l.free_until = free.then(clock::next_day);
            }
        });
    }

    // ---- What was recorded ----

    pub fn ask(&self, a: Ask) {
        self.usage.borrow().ask(a);
    }

    pub fn ask_figures(&self, reach: Reach) {
        let u = self.saved.settings().borrow().usage.clone();
        self.ask(Ask::Figures(reach, u));
    }

    pub fn reply(&self, a: Reply) {
        self.usage.borrow().reply(a);
    }

    /// The app under the pause screen is about to be asked to close.
    pub fn closes_covered(&self) {
        self.usage.borrow().closes_covered();
    }

    /// Writes what is left, before Countlet ends.
    pub fn end(&self) {
        self.usage.borrow_mut().end(Ended::Quit);
    }

    // ---- Folders and browsers ----

    pub fn folder(&self) -> Option<PathBuf> {
        self.usage.borrow().folder()
    }

    pub fn browser_folder(&self) -> Option<PathBuf> {
        self.folder().map(|f| f.join("Browser"))
    }

    /// Lets the extension reach Countlet only while the user wants to save something from it.
    fn link_browsers(&self, on: bool) {
        if self.linked.replace(Some(on)) == Some(on) {
            return;
        }
        if !on {
            self.known.browsers.take();
        }
        if let Some(folder) = self.browser_folder() {
            let done = link::register(&folder, on);
            if on && diag::check(Problem::LinkRegister, done).is_none() {
                self.linked.set(None);
                self.speaker.say("Couldn't connect Countlet to your browsers");
            }
        }
    }

    /// Writes the extension where the user can pick it.
    pub fn write_extension(&self) -> Option<PathBuf> {
        let folder = self.browser_folder()?;
        let done = link::write_extension(&folder, true).and_then(|_| link::write_extension(&folder, false));
        diag::check(Problem::LinkExtension, done)
    }
}
