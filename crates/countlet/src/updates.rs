//! Looks for a newer CountLet if the user wants that, tells about it, and installs it when nothing is disturbed.

use crate::{
    announcer::{Announcer, Telling},
    diag,
    parts::{message::Speaker, saved::Saved, views::Views},
    rest::Rest,
    signal::Me,
    timing::Timing,
    usage::Report,
    widget::stage::Stage,
    win::{clock, update, shell},
};
use countlet_core::{
    log::Deed,
    alerts::Alert,
    note::{Brief, Button},
    engine::State,
    update::{page, Release, Version},
};
use slint::{Timer, TimerMode};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    time::Duration,
};

/// The user has settled in by then, and the network is there.
const FIRST: Duration = Duration::from_secs(10);
const LOOK: Duration = Duration::from_secs(60);
const DAY: Duration = Duration::from_secs(24 * 3600);
/// After something went wrong on the way to GitHub.
const AGAIN: Duration = Duration::from_secs(30 * 60);
/// The installer ends CountLet long before this.
const INSTALLED_BY: Duration = Duration::from_secs(180);
/// So long after pressing the button, a window of the installer is no surprise.
const EXPECTED: Duration = Duration::from_secs(120);
/// The first question stays until somebody has seen it.
const QUESTION: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, PartialEq)]
enum Step {
    Idle,
    Looking,
    Offline,
    Latest,
    Found(Release),
    Loading(Release),
    Ready(Release, PathBuf),
    /// Since when.
    Installing(Release, Duration),
    Broken(Release),
}

pub struct Updates {
    me: Me<Updates>,
    saved: Rc<Saved>,
    timing: Rc<Timing>,
    stage: Rc<Stage>,
    announcer: Rc<Announcer>,
    rest: Rc<Rest>,
    views: Rc<Views>,
    folder: PathBuf,
    step: RefCell<Step>,
    /// The user has asked for this one, so it does not wait until everything is closed.
    wanted: Cell<bool>,
    /// When the user has asked for it.
    pressed: Cell<Duration>,
    /// The user looks at the page, where the answer can be read.
    by_user: Cell<bool>,
    /// When it looks next by itself.
    due: Cell<Duration>,
    /// Whether the user was asked since CountLet has opened.
    asked: Cell<bool>,
    in_focus: Cell<bool>,
    /// The version whose installation has ended, well or not, until the user is told.
    outcome: Cell<Option<Version>>,
    tick: Timer,
}

fn mine() -> Version {
    Version::parse(diag::VERSION).expect("CountLet has a version")
}

impl Updates {
    /// `beside` is a file in the folder for data that stays on this computer.
    pub fn new(stage: Rc<Stage>, announcer: Rc<Announcer>, rest: Rc<Rest>, views: Rc<Views>, beside: &std::path::Path) -> Rc<Self> {
        Rc::new_cyclic(|me| Updates {
            me: Me::new(me),
            saved: stage.saved.clone(),
            timing: stage.timing.clone(),
            stage,
            announcer,
            rest,
            views,
            folder: update::folder(beside),
            step: Step::Idle.into(),
            wanted: Cell::default(),
            pressed: Cell::default(),
            by_user: Cell::default(),
            due: Cell::default(),
            asked: Cell::default(),
            in_focus: Cell::default(),
            outcome: Cell::default(),
            tick: Timer::default(),
        })
    }

    /// After CountLet has opened.
    pub fn start(&self) {
        self.tick.start(TimerMode::SingleShot, FIRST, self.me.call(|u| {
            update::tidy(&u.folder);
            crate::face::tidy();
            u.see_how_it_went();
            u.look_around();
        }));
    }

    /// A focus begins or ends.
    pub fn take(&self, r: &Report) {
        if let Report::Focus(going) = r {
            self.in_focus.set(going.is_some());
        }
    }

    // ---- What the user chooses ----

    pub fn set_look(&self, on: bool) {
        self.saved.set(|s| (s.updates.look, s.updates.asked) = (on, true));
        if on {
            self.due.set(clock::now());
        } else {
            self.forget_own_ones();
        }
        self.look_around();
    }

    pub fn set_install(&self, on: bool) {
        self.saved.set(|s| s.updates.install = on);
        if !on {
            self.forget_own_ones();
        }
        self.look_around();
    }

    /// What CountLet has begun by itself ends. What the user has asked for goes on.
    fn forget_own_ones(&self) {
        let step = self.step.borrow().clone();
        if let (Step::Ready(r, _), false) = (step, self.wanted.get()) {
            self.go(Step::Found(r));
        }
    }

    /// The button on the page.
    pub fn press(&self) {
        let step = self.step.borrow().clone();
        match step {
            Step::Idle | Step::Offline | Step::Latest => self.look(true),
            Step::Found(_) if update::is_installed() => self.want(),
            Step::Found(r) | Step::Broken(r) => self.open_page(r.version),
            _ => {}
        }
    }

    fn want(&self) {
        self.wanted.set(true);
        self.pressed.set(clock::now());
        self.go_on();
    }

    fn open_page(&self, v: Version) {
        if !shell::open(&page(v)) {
            self.stage.say("Couldn't open your browser");
        }
    }

    /// The state in words, and the button that belongs to it, if it can be pressed.
    pub fn words(&self) -> (String, &'static str, bool) {
        let by_itself = self.saved.settings().borrow().updates.look;
        let known = |text: String| (text, "Install", false);
        match &*self.step.borrow() {
            Step::Idle if by_itself => ("CountLet looks for a new version by itself".into(), "Check now", true),
            Step::Idle => ("Look for a new version yourself, or let CountLet do it".into(), "Check now", true),
            Step::Looking => ("Looking for a new version…".into(), "Check now", false),
            Step::Offline => ("Couldn't reach GitHub. Please try again later".into(), "Check now", true),
            Step::Latest => ("This is the latest version".into(), "Check now", true),
            Step::Found(r) => {
                let does = if update::is_installed() { "Install" } else { "Open website" };
                (format!("Version {} is available", r.version), does, true)
            }
            Step::Loading(r) => known(format!("Downloading version {}…", r.version)),
            Step::Ready(r, _) => known(format!("Version {} installs as soon as no timer, break or target runs", r.version)),
            Step::Installing(r, _) => known(format!("Installing version {}. CountLet opens again by itself", r.version)),
            Step::Broken(r) => (format!("Version {} couldn't be installed", r.version), "Open website", true),
        }
    }

    // ---- What goes on by itself ----

    fn go(&self, s: Step) {
        self.step.replace(s);
        self.views.fill();
    }

    fn look_around(&self) {
        let (frozen, look, asked) = {
            let s = self.saved.settings().borrow();
            (s.is_frozen(clock::utc()), s.updates.look, s.updates.asked)
        };
        let asks = update::is_installed() && !asked && !look && !self.asked.get();
        if !frozen {
            self.tell_outcome();
            let idle = matches!(*self.step.borrow(), Step::Idle | Step::Offline | Step::Latest | Step::Found(_));
            if asks && self.can_tell() {
                self.ask();
            } else if look && idle && clock::now() >= self.due.get() {
                self.look(false);
            } else {
                self.go_on();
            }
        }
        // Without anything to do or to wait for, it does not wake the computer.
        let waits = matches!(*self.step.borrow(), Step::Ready(..) | Step::Installing(..));
        if look || asks || waits || self.outcome.get().is_some() {
            self.tick.start(TimerMode::Repeated, LOOK, self.me.call(Updates::look_around));
        } else {
            self.tick.stop();
        }
    }

    /// Nothing goes online before the user has said yes.
    fn ask(&self) {
        self.asked.set(true);
        let texts = ["Look for updates?", "CountLet can ask GitHub for a new version once a day. Nothing about you is sent."];
        let t = Telling::new(Alert::Update, texts.map(Into::into), ["No, thanks", "Yes"])
            .with_brief(Brief::new(Alert::Update, "Look for updates?", "Once a day, from GitHub"));
        self.announcer.ask(t, QUESTION, self.me.link(|u: &Updates, answer| match answer {
            Some(b) => u.set_look(b == Button::Main),
            None => u.saved.set(|s| s.updates.asked = true),
        }));
    }

    fn look(&self, by_user: bool) {
        self.by_user.set(by_user);
        self.due.set(clock::now() + DAY);
        self.go(Step::Looking);
        diag::did(Deed::UpdateLooked);
        update::look();
    }

    /// GitHub has answered, or not.
    pub fn take_release(&self, r: Option<Release>) {
        if *self.step.borrow() != Step::Looking {
            return;
        }
        match r {
            Some(r) if r.version > mine() => {
                self.wanted.set(false);
                self.go(Step::Found(r));
                self.go_on();
            }
            Some(_) => self.go(Step::Latest),
            None => {
                self.due.set(clock::now() + AGAIN);
                self.go(Step::Offline);
            }
        }
    }

    /// The installer is here, or could not be loaded.
    pub fn take_installer(&self, file: Option<PathBuf>) {
        let Step::Loading(r) = self.step.borrow().clone() else { return };
        match file {
            Some(file) => {
                self.go(Step::Ready(r, file));
                self.look_around();
            }
            None if self.wanted.get() => self.go(Step::Broken(r)),
            None => {
                self.due.set(clock::now() + AGAIN);
                self.go(Step::Offline);
            }
        }
    }

    fn go_on(&self) {
        let step = self.step.borrow().clone();
        match step {
            Step::Found(r) if self.wanted.get() || self.installs_itself(r.version) => {
                self.go(Step::Loading(r.clone()));
                update::load(&r, &self.folder);
            }
            Step::Found(r) => self.tell_about(r.version),
            Step::Ready(r, _) if !self.wanted.get() && !self.installs_itself(r.version) => self.go(Step::Found(r)),
            Step::Ready(r, file) if self.disturbs_nothing() => self.install(r, &file),
            // It should have ended CountLet.
            Step::Installing(r, since) if clock::now() >= since + INSTALLED_BY => self.fail(r),
            _ => {}
        }
    }

    fn installs_itself(&self, v: Version) -> bool {
        let u = &self.saved.settings().borrow().updates;
        // One that did not work is not tried again and again.
        u.look && u.install && u.skip != Some(v.to_string()) && update::is_installed()
    }

    fn disturbs_nothing(&self) -> bool {
        let v = self.timing.view();
        let busy = self.timing.is_under_way() || v.state == State::TimeUp || self.rest.is_on() || self.in_focus.get();
        // Without having asked for it, the user may be looking at something.
        let looks = || self.views.any_open() || v.final_time.is_some() || !self.can_tell();
        !busy && (self.wanted.get() || !looks())
    }

    fn can_tell(&self) -> bool {
        !(self.announcer.has_card() || self.announcer.is_held(Alert::Update) || self.stage.screen_is_full())
    }

    /// Once for each version.
    fn tell_about(&self, v: Version) {
        let known = self.saved.settings().borrow().updates.told == Some(v.to_string());
        if known || self.by_user.get() || !self.can_tell() {
            return;
        }
        self.saved.set(|s| s.updates.told = Some(v.to_string()));
        let does = if update::is_installed() { "Install" } else { "Open website" };
        let texts = [format!("CountLet {v} is available"), "You can also install it later on the General page.".into()];
        let t = Telling::new(Alert::Update, texts, ["Later", does])
            .with_brief(Brief::new(Alert::Update, format!("CountLet {v}"), "Ready to install"));
        self.announcer.tell(t, None, self.me.link(move |u, answer| {
            if answer == Some(Button::Main) {
                u.press();
            }
        }));
    }

    fn install(&self, r: Release, file: &std::path::Path) {
        // The next CountLet reads this.
        self.saved.settings().borrow_mut().updates.installing = Some(r.version.to_string());
        let _ = self.saved.save_now();
        let shown = self.wanted.get() && clock::now() < self.pressed.get() + EXPECTED && self.can_tell();
        if update::install(&r, file, shown) {
            diag::did(Deed::UpdateStarted);
            self.go(Step::Installing(r, clock::now()));
        } else {
            self.fail(r);
        }
    }

    fn fail(&self, r: Release) {
        self.saved.set(|s| (s.updates.installing, s.updates.skip) = (None, Some(r.version.to_string())));
        self.outcome.set(Some(r.version));
        self.go(Step::Broken(r));
        self.look_around();
    }

    fn tell_failure(&self, v: Version) {
        let texts = [format!("CountLet {v} couldn't be installed"), "You can download it from the website.".into()];
        let brief = Brief::new(Alert::Update, format!("CountLet {v}"), "Couldn't be installed");
        self.tell_with_page(texts, brief, "Open website", v);
    }

    fn tell_with_page(&self, texts: [String; 2], brief: Brief, does: &'static str, v: Version) {
        let t = Telling::new(Alert::Update, texts, ["Close", does])
            .with_brief(brief);
        self.announcer.tell(t, None, self.me.link(move |u, answer| {
            if answer == Some(Button::Main) {
                u.open_page(v);
            }
        }));
    }

    /// The last CountLet has started an installer.
    fn see_how_it_went(&self) {
        let Some(text) = self.saved.settings().borrow_mut().updates.installing.take() else { return };
        self.saved.save();
        let Some(v) = Version::parse(&text) else { return };
        if v > mine() {
            self.saved.set(|s| s.updates.skip = Some(text));
        }
        self.outcome.set(Some(v));
    }

    /// As soon as nothing is disturbed by it.
    fn tell_outcome(&self) {
        let Some(v) = self.outcome.get().filter(|_| self.can_tell()) else { return };
        self.outcome.set(None);
        if v > mine() {
            self.tell_failure(v);
        } else {
            let texts = [format!("CountLet is now version {v}"), "The update is installed.".into()];
            self.tell_with_page(texts, Brief::new(Alert::Update, format!("CountLet {v}"), "The update is installed"), "What's new", v);
        }
    }
}
