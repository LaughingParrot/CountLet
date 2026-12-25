//! Usage tracking as the interface sees it: makes the recording follow the settings, and asks for what was recorded.

use crate::{
    diag,
    parts::{message::Speaker, saved::Saved, tray_icon::TrayIcon},
    signal::Me,
    usage::{figures::Reach, store::KnownApp, AppRow, Ask, Report, Usage},
    win::{clock, hub::{self, News}, link},
};
use countlet_core::{
    care::Reply,
    focus::FocusList,
    health::Problem,
    log::What,
    settings::{HealthSettings, Settings, UsageSettings},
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
    /// What the user has named, as long as nothing was recorded for it.
    named_apps: RefCell<Vec<KnownApp>>,
    named_sites: RefCell<Vec<String>>,
}

impl Known {
    pub fn take(&self, r: &Report) {
        match r {
            Report::Apps(rows) => {
                let named = &mut *self.named_apps.borrow_mut();
                named.retain(|a| !rows.iter().any(|r| r.app.exe.eq_ignore_ascii_case(&a.exe)));
                let named = named.iter().map(|app| AppRow { app: app.clone(), recorded: false });
                self.apps.replace(named.chain(rows.iter().cloned()).collect());
            }
            Report::Sites(names) => {
                let named = &mut *self.named_sites.borrow_mut();
                named.retain(|s| !names.contains(s));
                self.sites.replace(named.iter().chain(names).cloned().collect());
            }
            Report::Browsers(exes) => drop(self.browsers.replace(exes.clone())),
            Report::Trouble(why) => self.trouble.set(why.unwrap_or_default()),
            _ => {}
        }
    }

    /// What stands at this place in the list of apps (0) or websites (1): whether it is a website, its name in lower
    /// case, and what the user reads.
    pub fn at(&self, kind: i32, i: i32) -> Option<(bool, String, String)> {
        let i = usize::try_from(i).ok()?;
        if kind == 1 {
            return self.sites.borrow().get(i).map(|s| (true, s.clone(), s.clone()));
        }
        self.apps.borrow().get(i).map(|r| (false, r.app.exe.to_lowercase(), r.app.name.clone()))
    }

    /// Puts an app into the list, unless it is there already. Gives its place.
    pub fn add_app(&self, app: KnownApp) -> usize {
        let mut apps = self.apps.borrow_mut();
        apps.iter().position(|r| r.app.exe.eq_ignore_ascii_case(&app.exe)).unwrap_or_else(|| {
            self.named_apps.borrow_mut().insert(0, app.clone());
            apps.insert(0, AppRow { app, recorded: false });
            0
        })
    }

    /// The same for a website.
    pub fn add_site(&self, site: String) -> usize {
        let mut sites = self.sites.borrow_mut();
        sites.iter().position(|s| *s == site).unwrap_or_else(|| {
            self.named_sites.borrow_mut().insert(0, site.clone());
            sites.insert(0, site);
            0
        })
    }
}

/// The earliest of these moments that is still to come.
fn next_of(ends: [Option<i64>; 3], now: i64) -> Option<i64> {
    ends.into_iter().flatten().filter(|t| *t > now).min()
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
    /// Whether browsers were told where CountLet is.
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

    /// The user's time is being watched just now.
    pub fn is_running(&self) -> bool {
        let now = clock::utc();
        self.saved.settings().borrow().to_watch(now).0.runs_at(now)
    }

    /// Turns it on and ends every pause of it.
    pub fn run(&self) {
        self.saved.settings().borrow_mut().frozen_until = None;
        self.change(|u| (u.on, u.paused_until) = (true, None));
    }

    // ---- What the settings say ----

    /// Makes the recording follow the settings.
    pub fn sync(&self) {
        let now = clock::utc();
        let (u, health, frozen, next) = {
            let mut s = self.saved.settings().borrow_mut();
            forget_ended(&mut s, now);
            let (u, health) = s.to_watch(now);
            let next = next_of([u.paused_until.filter(|_| u.on), s.health.paused_until, s.frozen_until], now);
            (u, health, s.is_frozen(now), next)
        };
        self.usage.borrow_mut().set(&u, now);
        self.usage.borrow().care(&health);
        self.tray.set_tip(match (u.on, u.is_paused(now)) {
            _ if frozen => "CountLet: frozen",
            (false, _) => "CountLet",
            (true, true) => "CountLet: usage tracking paused",
            (true, false) => "CountLet: tracking usage",
        });
        self.link_browsers(u.needs_browsers());
        match next {
            Some(until) => {
                // The clock can be changed meanwhile, so it looks again at least every minute.
                let wait = Duration::from_millis((until - now).clamp(100, 60_000) as u64);
                self.pause_end.start(TimerMode::SingleShot, wait, self.me.call(Tracking::check_pause));
            }
            None => self.pause_end.stop(),
        }
    }

    pub fn check_pause(&self) {
        let pauses = || {
            let s = self.saved.settings().borrow();
            [s.usage.paused_until, s.health.paused_until, s.frozen_until]
        };
        let before = pauses();
        if before != [None; 3] {
            self.sync();
            if pauses() != before {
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
        self.sync();
        self.saved.changed();
    }

    /// Everything but the timer rests until then, or goes on.
    pub fn freeze(&self, until: Option<i64>) {
        self.saved.settings().borrow_mut().frozen_until = until;
        self.sync();
        self.saved.changed();
    }

    /// Begins a focus, or ends the one that runs.
    pub fn focus(&self, list: Option<FocusList>) {
        self.usage.borrow().focus(list);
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

    /// A break covers the screens from now on, or no longer.
    pub fn in_break(&self, on: bool) {
        self.usage.borrow().in_break(on);
    }

    /// The app of this window under a pause screen is about to be asked to close.
    pub fn closes_covered(&self, window: isize) {
        self.usage.borrow().closes_covered(window);
    }

    /// Writes what is left, before CountLet ends.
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

    /// Lets the extension reach CountLet only while the user wants to save something from it.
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
                self.speaker.say("Couldn't connect CountLet to your browsers");
            }
            if on {
                diag::check(Problem::LinkExtension, link::refresh_extension(&folder));
            }
        }
    }

    /// Writes the extension where the user can pick it.
    pub fn write_extension(&self, firefox: bool) -> Option<PathBuf> {
        let folder = self.browser_folder()?;
        let done = link::write_extension(&folder, !firefox).and_then(|_| link::write_extension(&folder, firefox));
        diag::check(Problem::LinkExtension, done)
    }
}

/// Pauses that are over leave nothing behind.
fn forget_ended(s: &mut Settings, now: i64) {
    for until in [&mut s.usage.paused_until, &mut s.health.paused_until, &mut s.frozen_until] {
        *until = until.filter(|t| now < *t);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(exe: &str) -> KnownApp {
        KnownApp { exe: exe.into(), name: exe.into() }
    }

    #[test]
    fn pauses_end_one_after_another() {
        let mut s = Settings::default();
        (s.usage.paused_until, s.health.paused_until, s.frozen_until) = (Some(50), Some(100), Some(150));
        assert_eq!(next_of([Some(50), Some(100), Some(150)], 60), Some(100));
        assert_eq!(next_of([Some(50), None, None], 50), None);
        forget_ended(&mut s, 100);
        assert_eq!((s.usage.paused_until, s.health.paused_until, s.frozen_until), (None, None, Some(150)));
    }

    #[test]
    fn an_entry_of_the_lists() {
        let k = Known::default();
        k.take(&Report::Apps(vec![AppRow { app: app("A.exe"), recorded: true }]));
        k.take(&Report::Sites(vec!["a.org".into()]));
        assert_eq!(k.at(0, 0), Some((false, "a.exe".into(), "A.exe".into())));
        assert_eq!(k.at(1, 0), Some((true, "a.org".into(), "a.org".into())));
        assert_eq!([k.at(0, 1), k.at(1, -1)], [None, None]);
    }

    #[test]
    fn what_the_user_names_stays_in_the_lists() {
        let k = Known::default();
        k.take(&Report::Apps(vec![AppRow { app: app("a.exe"), recorded: true }]));
        k.take(&Report::Sites(vec!["a.org".into()]));
        assert_eq!([k.add_app(app("A.EXE")), k.add_app(app("new.exe")), k.add_app(app("new.exe"))], [0, 0, 0]);
        assert_eq!([k.add_site("b.org/x".into()), k.add_site("a.org".into())], [0, 1]);
        // The lists are read again, and later something is recorded for the new app.
        k.take(&Report::Apps(vec![AppRow { app: app("a.exe"), recorded: true }]));
        k.take(&Report::Sites(vec!["a.org".into()]));
        assert_eq!((k.apps.borrow().len(), k.sites.borrow().clone()), (2, vec!["b.org/x".to_owned(), "a.org".into()]));
        let rows = ["a.exe", "New.exe"].map(|e| AppRow { app: app(e), recorded: true }).to_vec();
        k.take(&Report::Apps(rows.clone()));
        assert_eq!(*k.apps.borrow(), rows);
    }
}
