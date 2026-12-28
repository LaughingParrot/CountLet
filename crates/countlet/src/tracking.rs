//! Usage tracking as the interface sees it: makes the recording follow the settings, and asks for what was recorded.

use crate::{
    diag,
    parts::{message::Speaker, saved::Saved},
    signal::{Me, Signal},
    usage::{browsers::Connected, figures::Reach, store::KnownApp, AppRow, Ask, Report, Usage},
    win::{call, clock, hub::{self, News}, link},
};
use countlet_core::{
    browser::{called, can_mark_private, is_known, private_in, title, PRIVATE_KEY},
    care::Reply,
    focus::FocusList,
    health::Problem,
    log::{Deed, What},
    settings::{file_of, HealthSettings, Pause, Settings, UsageSettings},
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
    /// The browsers whose extension is connected.
    pub browsers: RefCell<Vec<Connected>>,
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
            Report::Browsers(all) => drop(self.browsers.replace(all.clone())),
            Report::Trouble(why) => self.trouble.set(why.unwrap_or_default()),
            _ => {}
        }
    }

    /// The browser at the other end of this connection of its extension, or nothing if it is not known yet.
    pub fn browser_of(&self, relay: isize) -> String {
        self.browsers.borrow().iter().find(|c| c.relays.contains(&relay)).map(|c| c.exe.clone()).unwrap_or_default()
    }

    /// The browsers whose private windows can have a limit of their own, by their names.
    pub fn private_browsers(&self) -> Vec<String> {
        let mut all: Vec<String> = self.browsers.borrow().iter().map(|c| c.exe.to_lowercase()).collect();
        all.extend(self.apps.borrow().iter().map(|r| r.app.exe.to_lowercase()).filter(|exe| is_known(exe)));
        all.sort_by_key(|exe| title(exe));
        all.dedup();
        all
    }

    /// Whether anything tells CountLet that a window of this browser is private.
    pub fn sees_private(&self, exe: &str) -> bool {
        can_mark_private(exe) || self.browsers.borrow().iter().any(|c| c.exe.eq_ignore_ascii_case(exe))
    }

    /// The name of the app with this file name.
    pub fn name_of(&self, exe: &str) -> Option<String> {
        self.apps.borrow().iter().find(|r| r.app.exe.eq_ignore_ascii_case(exe)).map(|r| r.app.name.clone())
    }

    /// What stands at this place in the list of apps (0), websites (1) or private browsing (2), which begins with that in
    /// all browsers: whether it is a website, its name in lower
    /// case, and what the user reads.
    pub fn at(&self, kind: i32, i: i32) -> Option<(bool, String, String)> {
        let i = usize::try_from(i).ok()?;
        if kind == 2 {
            let key = if i == 0 { PRIVATE_KEY.to_owned() } else { private_in(self.private_browsers().get(i - 1)?) };
            let title = called(&key);
            return Some((true, key, title));
        }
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

pub struct Tracking {
    me: Me<Tracking>,
    pub known: Known,
    usage: RefCell<Usage<fn(Report)>>,
    saved: Rc<Saved>,
    speaker: Rc<dyn Speaker>,
    /// Runs when a pause may be over.
    pause_end: Timer,
    /// Whether browsers were told where CountLet is.
    linked: Cell<Option<bool>>,
    frozen: Cell<bool>,
    /// CountLet is frozen from now on, or no longer.
    pub frozen_changed: Signal<bool>,
}

impl Tracking {
    pub fn new(path: PathBuf, saved: Rc<Saved>, speaker: Rc<dyn Speaker>) -> Rc<Self> {
        let usage = Usage::new(path, (|r| hub::tell(News::Usage(r))) as fn(Report));
        Rc::new_cyclic(|me| Tracking {
            me: Me::new(me),
            known: Known::default(),
            usage: usage.into(),
            saved,
            speaker,
            pause_end: Timer::default(),
            linked: Cell::new(None),
            frozen: Cell::default(),
            frozen_changed: Signal::default(),
        })
    }

    pub fn is_on(&self) -> bool {
        self.saved.settings().borrow().usage.on
    }

    /// The name of the app with this key, or of its file if it was never used with tracking on.
    pub fn title_of(&self, key: &str) -> String {
        let file = file_of(key);
        self.known.name_of(file).unwrap_or_else(|| file.trim_end_matches(".exe").to_owned())
    }

    pub fn shows_icons(&self) -> bool {
        self.saved.settings().borrow().usage.icons
    }

    /// The user's time is being watched just now.
    pub fn is_running(&self) -> bool {
        let now = clock::utc();
        self.saved.settings().borrow().to_watch(now).0.runs_at(now)
    }

    /// The user turns it on or off. That counts also while Do not disturb has turned it off.
    pub fn turn(&self, on: bool) {
        self.saved.settings().borrow_mut().health.tracks_anyway = on;
        self.change(|u| (u.on, u.paused_until) = (on, None));
    }

    // ---- What the settings say ----

    /// Makes the recording follow the settings.
    pub fn sync(&self) {
        let now = clock::utc();
        let (u, health, next, frozen) = {
            let mut s = self.saved.settings().borrow_mut();
            s.forget_ended(now);
            let (u, health) = s.to_watch(now);
            (u, health, s.next_end(now), s.is_frozen(now))
        };
        call::set_apps(self.saved.settings().borrow().health.calls.all(false));
        self.usage.borrow_mut().set(&u, now);
        self.usage.borrow().care(&health);
        self.link_browsers(u.sites || u.private);
        if !u.runs_at(now) || !u.needs_browsers() {
            self.known.browsers.take();
        }
        match next {
            Some(until) => {
                // The clock can be changed meanwhile, so it looks again at least every minute.
                let wait = Duration::from_millis((until - now).clamp(100, 60_000) as u64);
                self.pause_end.start(TimerMode::SingleShot, wait, self.me.call(Tracking::check_pause));
            }
            None => self.pause_end.stop(),
        }
        if self.frozen.replace(frozen) != frozen {
            self.frozen_changed.send(frozen);
        }
    }

    pub fn check_pause(&self) {
        let pauses = || {
            let s = self.saved.settings().borrow();
            (s.usage.paused_until, s.health.paused_until, s.frozen_until)
        };
        let before = pauses();
        if before != (None, None, None) {
            self.sync();
            if pauses() != before {
                self.saved.changed();
            }
        }
    }

    pub fn change(&self, change: impl FnOnce(&mut UsageSettings)) {
        let was = self.is_on();
        change(&mut self.saved.settings().borrow_mut().usage);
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

    /// A button near TickLet changes several of these at once.
    pub fn press(&self, change: impl FnOnce(&mut Settings) -> bool) -> bool {
        let done = change(&mut self.saved.settings().borrow_mut());
        self.sync();
        self.saved.changed();
        done
    }

    /// Everything rests until then, or goes on.
    pub fn freeze(&self, until: Option<Pause>) {
        self.saved.settings().borrow_mut().frozen_until = until;
        self.sync();
        self.saved.changed();
    }

    /// Begins a focus, or ends the one that runs.
    pub fn focus(&self, list: Option<FocusList>) {
        diag::did(if list.is_some() { Deed::FocusStarted } else { Deed::FocusEnded });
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
        pretend!(also |d| if d.no_lists.get() && matches!(a, Ask::Apps) {
            return;
        });
        self.usage.borrow().ask(a);
    }

    pub fn ask_figures(&self, reach: Reach) {
        let u = self.saved.settings().borrow().usage.clone();
        self.ask(Ask::Figures(reach, Box::new(u)));
    }

    pub fn reply(&self, a: Reply) {
        pretend!(also |d| d.replied.borrow_mut().push(a.clone()));
        self.usage.borrow().reply(a);
    }

    /// The website in this window of a browser, if CountLet may know it.
    pub fn site_in(&self, window: isize) -> Option<String> {
        pretend!(|d| d.site.borrow().clone().filter(|_| d.others().0 as isize == window));
        self.usage.borrow().site_in(window)
    }

    /// A break covers the screens from now on, or no longer.
    pub fn in_break(&self, on: bool) {
        self.usage.borrow().in_break(on);
    }

    /// A call has begun or ended.
    pub fn in_call(&self, on: bool) {
        self.usage.borrow().in_call(on);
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

    /// Lets the extension reach CountLet only while the user wants to save something from it. It stays so while tracking
    /// is off, because its window can turn that on again, and because nothing may cover a call.
    fn link_browsers(&self, on: bool) {
        if self.linked.replace(Some(on)) == Some(on) {
            return;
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

#[cfg(test)]
mod tests {
    use super::*;

    fn app(exe: &str) -> KnownApp {
        KnownApp { exe: exe.into(), name: exe.into() }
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
