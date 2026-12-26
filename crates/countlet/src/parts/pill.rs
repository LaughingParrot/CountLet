//! A short message as a small pill near the app in front. The user can put it elsewhere, which counts for that app
//! until CountLet closes.

use super::{
    grip::{Grip, Pull, Released},
    popup,
};
use crate::{
    win::{
        program::exe_of,
        input,
        screens,
        shell,
        window,
    },
    NoteText, PillWindow,
};
use countlet_core::{
    geometry::{self, Rect},
    spots::{Near, Place},
};
use slint::{ComponentHandle, Timer, TimerMode};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    time::{Duration, Instant},
};
use windows::Win32::Foundation::HWND;

const LEAVES: Duration = Duration::from_millis(300);
const FRAME: Duration = Duration::from_millis(8);
const DRAG_START: i32 = 4;
/// Below the title bar of the app.
const BELOW_TITLE: f32 = 52.0;
const IN_FULL: f32 = 20.0;
const MARGIN: f32 = 8.0;

/// Where it belongs.
#[derive(Clone, Copy)]
pub enum At {
    Near { app: HWND, place: Place, ticklet: Option<Rect> },
    /// Beside this, which it belongs to.
    Beside(Rect),
}

struct Shown {
    window: PillWindow,
    /// The app and what its place is measured from. Nothing if it does not belong to an app.
    home: Option<(String, Near, f32)>,
    scale: f32,
    area: Rect,
    spot: Cell<(i32, i32)>,
    asks: bool,
    leaving: Cell<bool>,
}

#[derive(Default)]
pub struct Pill {
    shown: RefCell<Option<Shown>>,
    end: Timer,
    follow: Timer,
    grip: Grip,
    /// From the middle of the app's upper edge, without the display scale.
    moved: RefCell<HashMap<String, (f32, f32)>>,
}

fn near(app: HWND, ticklet: Option<Rect>) -> Option<(Near, f32)> {
    let frame = window::frame(app).filter(|_| window::is_open(app))?;
    let middle = (frame.x + frame.w / 2, frame.y + frame.h / 2);
    let screen = screens::screen_at(middle)?;
    let scale = screens::scale_at(middle);
    let px = |v: f32| (v * scale).round() as i32;
    let whole = frame.w >= screen.all.w && frame.h >= screen.all.h;
    let area = if whole { screen.all } else { screen.work };
    let title = px(if whole { IN_FULL } else { BELOW_TITLE });
    Some((Near { app: frame, area, title, margin: px(MARGIN), ticklet }, scale))
}

/// In pixels, as large as it is now.
fn size_of(p: &PillWindow, scale: f32) -> (i32, i32) {
    ((p.get_full_width() * scale).ceil() as i32, (p.get_full_height() * scale).round() as i32)
}

impl Pill {
    /// False if there is nowhere to show it. `answered` gets true for the main button, false for the other one, and
    /// nothing for a click on a pill without any.
    pub fn show(self: &Rc<Self>, note: NoteText, at: At, ground: slint::Color, answered: Rc<dyn Fn(Option<bool>)>) -> bool {
        let Ok(p) = window::quietly(PillWindow::new) else { return false };
        let asks = !(note.first.is_empty() && note.second.is_empty());
        p.set_note(note);
        p.set_ground(ground);
        p.set_still(!shell::animations());
        let (home, scale, area, spot) = match at {
            At::Near { app, place, ticklet } => {
                let Some((near, scale)) = near(app, ticklet) else { return false };
                // The app counts, not its window.
                let (name, size) = (exe_of(app), size_of(&p, scale));
                let moved = self.moved.borrow().get(&name).copied();
                let px = |(x, y): (f32, f32)| ((x * scale).round() as i32, (y * scale).round() as i32);
                let spot = moved.map_or_else(|| near.spot(place, size), |by| near.moved_spot(px(by), size));
                (Some((name, near, scale)), scale, near.area, spot)
            }
            At::Beside(r) => {
                let scale = screens::scale_at((r.x + r.w / 2, r.y + r.h / 2));
                let area = geometry::nearest(r, &screens::work_areas()).unwrap_or(r);
                let spot = geometry::message_spot(r, size_of(&p, scale), area, (6.0 * scale) as i32);
                (None, scale, area, (spot.x, spot.y))
            }
        };
        self.connect(&p, asks, answered);
        let shown = popup::show(&p, spot, move |p, h| {
            // It takes clicks, but never the keyboard.
            window::make_floating(h, false);
            window::move_to(h, spot.0, spot.1);
            p.set_shown(true);
        });
        if !shown {
            return false;
        }
        pretend!(also |d| d.pill.replace(p.as_weak()));
        self.grip.release();
        self.follow.stop();
        self.end.stop();
        let new = Shown { window: p, home, scale, area, spot: Cell::new(spot), asks, leaving: Cell::default() };
        if let Some(old) = self.shown.replace(Some(new)) {
            popup::close(old.window);
        }
        true
    }

    fn connect(self: &Rc<Self>, p: &PillWindow, asks: bool, answered: Rc<dyn Fn(Option<bool>)>) {
        let me = Rc::downgrade(self);
        let link = |f: fn(&Rc<Pill>)| {
            let me = me.clone();
            move || {
                if let Some(me) = me.upgrade() {
                    f(&me);
                }
            }
        };
        p.on_pressed(link(Pill::press));
        p.on_dragged(link(Pill::drag));
        let f = answered.clone();
        p.on_answered(move |i| f(Some(i == 1)));
        let weak = me.clone();
        p.on_released(move || {
            let Some(me) = weak.upgrade() else { return };
            me.follow.stop();
            if me.grip.release() == Some(Released::Click) {
                if asks { me.open() } else { answered(None) }
            }
        });
        p.on_hovered(move |on| {
            if let Some(me) = me.upgrade().filter(|_| on) {
                me.open();
            }
        });
    }

    /// The mouse is on it, so that its buttons come. The text stays where it is.
    fn open(&self) {
        let shown = self.shown.borrow();
        let Some(s) = shown.as_ref().filter(|s| s.asks && !s.window.get_open()) else { return };
        let old = s.rect();
        s.window.set_open(true);
        let (w, h) = size_of(&s.window, s.scale);
        let up = old.y + h > s.area.y + s.area.h;
        s.window.set_up(up);
        let new = Rect::new(old.x + (old.w - w) / 2, if up { old.y + old.h - h } else { old.y }, w, h).inside(s.area);
        s.spot.set((new.x, new.y));
        if let Some(h) = window::handle(s.window.window()) {
            window::move_to(h, new.x, new.y);
        }
    }

    /// The countdown in it goes on.
    pub fn count(&self, note: NoteText) {
        if let Some(s) = self.shown.borrow().as_ref().filter(|s| !s.leaving.get()) {
            s.window.set_note(note);
        }
    }

    /// The mouse is on it, or drags it.
    pub fn is_held(&self) -> bool {
        self.shown.borrow().as_ref().is_some_and(|s| !s.leaving.get() && (s.window.get_held() || self.grip.is_pressed()))
    }

    fn press(self: &Rc<Self>) {
        let Some(r) = self.shown.borrow().as_ref().map(Shown::rect) else { return };
        self.grip.press(input::cursor(), r);
        let me = Rc::downgrade(self);
        // Some moves are never reported: those that end at the same point of the moving window.
        self.follow.start(TimerMode::Repeated, FRAME, move || {
            if let Some(me) = me.upgrade() {
                me.drag();
            }
        });
    }

    fn drag(self: &Rc<Self>) {
        let pull = self.grip.pull(input::cursor(), input::button_held(), Instant::now(), DRAG_START);
        match pull {
            Pull::Nothing => {}
            Pull::Lost { .. } => self.follow.stop(),
            Pull::Moved { start, by, .. } => self.put((start.x + by.0, start.y + by.1)),
        }
    }

    /// The mouse has carried it here.
    fn put(&self, to: (i32, i32)) {
        let shown = self.shown.borrow();
        let Some(s) = shown.as_ref() else { return };
        let mut to = to;
        if let Some((app, near, scale)) = &s.home {
            let by = near.moved_by(to, s.size().0);
            to = near.moved_spot(by, s.size());
            let (x, y) = near.moved_by(to, s.size().0);
            self.moved.borrow_mut().insert(app.clone(), (x as f32 / scale, y as f32 / scale));
        }
        s.spot.set(to);
        if let Some(h) = window::handle(s.window.window()) {
            window::move_to(h, to.0, to.1);
        }
    }

    pub fn close(self: &Rc<Self>) {
        match self.shown.borrow().as_ref() {
            Some(s) if !s.leaving.replace(true) => s.window.set_shown(false),
            _ => return,
        }
        self.after(LEAVES, |me| {
            if let Some(s) = me.shown.take() {
                popup::close(s.window);
            }
        });
    }

    fn after(self: &Rc<Self>, wait: Duration, then: fn(&Rc<Self>)) {
        let me = Rc::downgrade(self);
        self.end.start(TimerMode::SingleShot, wait, move || {
            if let Some(p) = me.upgrade() {
                then(&p);
            }
        });
    }
}

impl Shown {
    fn size(&self) -> (i32, i32) {
        size_of(&self.window, self.scale)
    }

    fn rect(&self) -> Rect {
        let (x, y) = self.spot.get();
        let (w, h) = self.size();
        Rect::new(x, y, w, h)
    }
}
