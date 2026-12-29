//! Placing TickLet by hand in an app: the screens go dark, and only TickLet can be moved. No picture is taken for it.

use super::{seat::hwnd, snap::Snap, stage::Stage};
use crate::{
    parts::{self, message::Speaker, views::Views},
    signal::Me,
    win::{
        bars, call,
        program::{behind, Seen},
        screens, window,
    },
    PlacingWindow,
};
use slint::{ComponentHandle, PhysicalSize, Timer, TimerMode};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

/// Until the settings are out of the way and the app is in front.
const SOON: Duration = Duration::from_millis(400);

pub struct Placing {
    me: Me<Placing>,
    stage: Rc<Stage>,
    snap: Rc<Snap>,
    views: Rc<Views>,
    /// The apps in which the user still has to place it.
    waiting: RefCell<Vec<String>>,
    covers: RefCell<Vec<PlacingWindow>>,
    window: Cell<isize>,
    /// The user came from the settings and goes back there.
    from_settings: Cell<bool>,
    soon: Timer,
}

impl Placing {
    pub fn new(stage: Rc<Stage>, snap: Rc<Snap>, views: Rc<Views>) -> Rc<Self> {
        let p = Rc::new_cyclic(|me| Placing {
            me: Me::new(me),
            stage,
            snap,
            views,
            waiting: RefCell::default(),
            covers: RefCell::default(),
            window: Cell::default(),
            from_settings: Cell::default(),
            soon: Timer::default(),
        });
        p.snap.placing_ready.connect(p.me.link(|p, ()| p.cover()));
        p.snap.placing_lost.connect(p.me.link(|p, ()| {
            p.end(false);
            p.stage.say("The title bar of this app can't be used now");
        }));
        p.snap.work_changed.connect(p.me.link(|p, ()| p.look()));
        p
    }

    /// The user has chosen By hand for these. The first one that is open comes now, and the others when they are used next.
    pub fn want(&self, apps: &[String]) {
        self.forget(apps);
        self.waiting.borrow_mut().extend(apps.iter().cloned());
        let open = apps.iter().find_map(|a| Some((a.clone(), bars::window_of(a)?)));
        if let Some((app, h)) = open.filter(|_| self.is_possible()) {
            self.start(&app, h.0 as isize, true);
        }
    }

    pub fn forget(&self, apps: &[String]) {
        self.waiting.borrow_mut().retain(|w| !apps.contains(w));
    }

    /// Nothing may get dark in a call, over a film or in a game.
    fn is_possible(&self) -> bool {
        let free = !self.stage.is_off() && !self.stage.screen_is_full() && !self.stage.grip.is_pressed();
        free && !call::is_on() && self.window.get() == 0 && self.stage.saved.settings().borrow().snap.title_bar
    }

    /// Another app is in use.
    fn look(&self) {
        let Some(h) = self.snap.last_app() else { return };
        if self.window.get() != 0 {
            if h.0 as isize != self.window.get() {
                self.end(true);
            }
            return;
        }
        if self.waiting.borrow().is_empty() || !self.is_possible() {
            return;
        }
        let app = self.waiting.borrow().iter().find(|a| bars::is_of(h, a)).cloned();
        if let Some(app) = app.filter(|_| bars::is_suitable(h)) {
            self.start(&app, h.0 as isize, false);
        }
    }

    fn start(&self, app: &str, window: isize, from_settings: bool) {
        self.waiting.borrow_mut().retain(|w| w != app);
        self.window.set(window);
        self.from_settings.set(from_settings);
        if from_settings {
            if let Some(h) = self.views.settings_in_view() {
                window::minimise(h);
                self.views.moved.send(());
            }
            window::focus(hwnd(window));
        }
        self.soon.start(TimerMode::SingleShot, SOON, self.me.call(move |p| p.snap.start_placing(window)));
    }

    /// TickLet is in the title bar. Everything else gets dark.
    fn cover(&self) {
        let window = self.window.get();
        if !self.covers.borrow().is_empty() || window == 0 {
            return;
        }
        let app = match behind(hwnd(window)) {
            Seen::App(p) => p.name(),
            _ => "this app".into(),
        };
        let at = window::frame(hwnd(window)).and_then(|f| screens::screen_at((f.x + f.w / 2, f.y + f.h / 2)));
        let ticklet = self.stage.body.handle();
        for (i, screen) in screens::screens().into_iter().enumerate() {
            let Ok(w) = window::quietly(PlacingWindow::new) else { continue };
            let r = screen.all;
            let main = at.map_or(i == 0, |s| s.all == r);
            w.set_main(main);
            w.set_app(app.as_str().into());
            w.on_done(self.me.link(|p, save| p.end(save)));
            w.window().set_size(PhysicalSize::new(r.w as u32, r.h as u32));
            let shown = parts::show(&w, (r.x, r.y), move |_, h| {
                window::cover_screen(h, r);
                if main {
                    window::take_keyboard(h);
                }
                if let Some(t) = ticklet {
                    window::raise(t);
                }
            });
            if shown {
                pretend!(also |d| d.placing.replace(w.as_weak()));
                self.covers.borrow_mut().push(w);
            }
        }
    }

    /// Also when a call begins.
    pub fn end(&self, save: bool) {
        let window = self.window.replace(0);
        if window == 0 {
            return;
        }
        self.soon.stop();
        self.stage.grip.release();
        self.covers.take().into_iter().for_each(parts::close);
        let begun = self.stage.placing.get();
        let saved = begun && self.snap.end_placing(save);
        // It may still have been in the hand, and nothing else hears that it no longer is.
        self.stage.pin.set(None);
        self.snap.hide_landing();
        self.stage.saved.changed();
        if self.from_settings.replace(false) {
            self.views.open_settings();
        } else if window::ours_in_front() {
            window::give_back(hwnd(window));
        }
        if begun && save && !saved {
            self.stage.say("Nothing was saved, because TickLet wasn't in the title bar");
        }
    }
}
