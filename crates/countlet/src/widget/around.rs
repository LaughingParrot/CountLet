//! The panel that a right click opens around TickLet, with the waiting messages beside it. What its buttons mean is
//! decided elsewhere.

use super::{inbox::Inbox, stage::Stage};
use crate::{
    parts,
    signal::{Me, Signal},
    win::{clock, hotkeys::Esc, hub, input, screens, window},
    AroundButton, AroundSign, AroundWindow,
};
use countlet_core::{
    around::{Around, Button, Deed},
    geometry::{around_spot, nearest, Rect},
};
use slint::{ComponentHandle, ModelRc, Timer, TimerMode, VecModel};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

/// How often to look whether the user has clicked elsewhere.
const LOOK: Duration = Duration::from_millis(30);
/// So long the mouse can be elsewhere. A click there is not always seen, for example in an app with more rights.
const FORGOTTEN: Duration = Duration::from_secs(10);

pub struct AroundPanel {
    me: Me<AroundPanel>,
    stage: Rc<Stage>,
    inbox: Rc<Inbox>,
    window: RefCell<Option<AroundWindow>>,
    /// What each button of both rows does.
    deeds: RefCell<[Vec<Deed>; 2]>,
    /// TickLet when the panel was laid around it.
    laid: Cell<Option<(Rect, bool)>>,
    /// The mouse was on TickLet or the panel last.
    seen: Cell<Duration>,
    look: Timer,
    /// The panel has no keyboard, so Windows sends this key to CountLet while it is open.
    esc: RefCell<Option<Esc>>,
    /// The user wants to see it. Whoever listens calls `open`.
    pub wanted: Signal,
    pub pressed: Signal<Deed>,
    /// Whether TickLet fits where it sits.
    pub fits: Signal<bool>,
}

fn sign(d: Deed) -> AroundSign {
    match d {
        Deed::SwitchShape => AroundSign::Shape,
        Deed::Target => AroundSign::Target,
        Deed::DoNotDisturb => AroundSign::Quiet,
        Deed::TickLet => AroundSign::Ticklet,
        Deed::Tracking => AroundSign::Tracking,
        Deed::Alerts => AroundSign::Alerts,
        Deed::TimeLimit => AroundSign::Limit,
        Deed::Snapping => AroundSign::Snapping,
        Deed::CallApp => AroundSign::Call,
    }
}

fn row(all: &[Button]) -> ModelRc<AroundButton> {
    let button = |b: &Button| AroundButton { sign: sign(b.deed), on: b.on, usable: b.usable, name: b.name.as_str().into() };
    ModelRc::new(VecModel::from(all.iter().map(button).collect::<Vec<_>>()))
}

pub fn fill(w: &AroundWindow, a: &Around) {
    w.set_about(a.title.as_str().into());
    w.set_everywhere(row(&a.all));
    w.set_here(row(&a.here));
    w.set_asks_fit(a.asks_fit);
}

impl AroundPanel {
    pub fn new(stage: Rc<Stage>, inbox: Rc<Inbox>) -> Rc<Self> {
        let panel = Rc::new_cyclic(|me| AroundPanel {
            me: Me::new(me),
            stage,
            inbox,
            window: RefCell::default(),
            deeds: RefCell::default(),
            laid: Cell::default(),
            seen: Cell::default(),
            look: Timer::default(),
            esc: RefCell::default(),
            wanted: Signal::default(),
            pressed: Signal::default(),
            fits: Signal::default(),
        });
        panel.stage.asked.connect(panel.me.link(|p, ()| p.toggle()));
        panel.inbox.answered.connect(panel.me.link(|p, ()| p.close()));
        panel
    }

    fn toggle(&self) {
        if self.window.borrow().is_some() {
            self.close();
        } else if self.may_open() {
            self.wanted.send(());
        }
    }

    fn may_open(&self) -> bool {
        let s = &self.stage;
        !(s.is_hidden() || s.is_inside() || s.sight.is_full() || s.placing.get() || s.grip.is_pressed() || s.seat.hopping.get())
    }

    /// `fits_in` is the app that TickLet sits in, if the panel is about another one.
    pub fn open(&self, a: &Around, fits_in: &str) {
        let Ok(w) = window::quietly(AroundWindow::new) else { return };
        w.set_dark(self.stage.is_dark());
        self.deeds.replace([&a.all, &a.here].map(|row| row.iter().map(|b| b.deed).collect()));
        fill(&w, a);
        w.set_fits_in(fits_in.into());
        let f = self.me.link(|p, (row, i)| p.press(row, i));
        w.on_pressed(move |row, i| f((row, i)));
        w.on_fits(self.me.link(|p, yes| p.fits.send(yes)));
        let spot = self.fit(&w);
        let (ticklet, taskbar) = (self.stage.body.handle(), self.stage.seat.taskbar());
        let shown = parts::show(&w, (spot.x, spot.y), move |_, h| {
            window::make_floating(h, false);
            window::belong_to(h, taskbar);
            window::move_to(h, spot.x, spot.y);
            if let Some(t) = ticklet {
                window::put_below(h, t);
            }
        });
        if !shown {
            return;
        }
        pretend!(also |d| d.around.replace(w.as_weak()));
        self.window.replace(Some(w));
        self.esc.replace(Esc::take(hub::window()));
        self.seen.set(clock::now());
        self.look.start(TimerMode::Repeated, LOOK, self.me.call(AroundPanel::check));
    }

    /// Something has changed while it is open.
    pub fn show(&self, a: &Around) {
        if let Some(w) = self.window.borrow().as_ref() {
            fill(w, a);
        }
    }

    fn press(&self, row: i32, i: i32) {
        let at = |v: i32| usize::try_from(v).unwrap_or(usize::MAX);
        let deed = self.deeds.borrow().get(at(row)).and_then(|r| r.get(at(i)).copied());
        if let Some(d) = deed {
            self.pressed.send(d);
        }
    }

    /// Gives it the size that TickLet needs, and the place around it. The messages come beside it.
    fn fit(&self, w: &AroundWindow) -> Rect {
        let (shape, scale) = (self.stage.body.shape(), self.stage.body.scale());
        w.set_snapped(self.stage.seat.is_snapped());
        w.set_face_width(shape.w as f32 / scale);
        w.set_face_height(shape.h as f32 / scale);
        let px = |v: f32| (v * scale).ceil() as i32;
        let screens = screens::screen_at((shape.x + shape.w / 2, shape.y + shape.h / 2)).map(|s| s.all);
        // In the taskbar it lies below the working area, and the panel has to be above.
        let area = nearest(shape, &screens::work_areas()).or(screens).unwrap_or(shape);
        let (spot, upwards) = around_spot(shape, (px(w.get_full_width()), px(w.get_full_height())), area, px(w.get_margin()));
        w.set_upwards(upwards);
        self.laid.set(Some((shape, self.stage.seat.is_snapped())));
        self.inbox.show_beside(Some((spot, upwards)));
        spot
    }

    /// Follows the size and place of TickLet.
    fn lay_out(&self) {
        if self.laid.get() == Some((self.stage.body.shape(), self.stage.seat.is_snapped())) {
            return;
        }
        if let Some(w) = self.window.borrow().as_ref() {
            let spot = self.fit(w);
            if let Some(h) = window::handle(w.window()) {
                window::move_to(h, spot.x, spot.y);
            }
        }
    }

    fn spot(&self) -> Option<Rect> {
        let (w, scale) = (self.window.borrow(), self.stage.body.scale());
        let w = w.as_ref()?;
        let size = [w.get_full_width(), w.get_full_height()].map(|v| (v * scale).ceil() as i32);
        let shape = self.laid.get()?.0;
        let area = nearest(shape, &screens::work_areas())?;
        Some(around_spot(shape, (size[0], size[1]), area, (w.get_margin() * scale).ceil() as i32).0)
    }

    fn check(&self) {
        let mouse = input::cursor();
        let on_messages = self.inbox.point(mouse);
        if on_messages || self.spot().is_some_and(|r| r.contains(mouse, 0)) || self.stage.body.shape().contains(mouse, 0) {
            self.seen.set(clock::now());
        } else if input::any_button_held() || clock::now() > self.seen.get() + FORGOTTEN {
            return self.close();
        }
        if self.may_open() {
            self.lay_out();
        } else {
            self.close();
        }
    }

    pub fn close(&self) {
        self.look.stop();
        self.esc.take();
        if let Some(w) = self.window.take() {
            parts::close(w);
        }
        self.laid.set(None);
        self.inbox.show_beside(None);
    }
}
