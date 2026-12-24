//! A short message as a small pill near the app in front. The user can put it elsewhere, which counts for that app
//! until CountLet closes.

use super::{
    grip::{Grip, Pull, Released},
    popup,
};
use crate::{
    win::{
        program::{behind, Seen},
        window,
    },
    PillWindow,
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

/// Matches `pill.slint`.
const HEIGHT: f32 = 32.0;
const LEAVES: Duration = Duration::from_millis(300);
/// After the mouse has left it.
const LINGERS: Duration = Duration::from_millis(1200);
const FRAME: Duration = Duration::from_millis(8);
const DRAG_START: i32 = 4;
/// Below the title bar of the app.
const BELOW_TITLE: f32 = 52.0;
const IN_FULL: f32 = 20.0;
const MARGIN: f32 = 8.0;

pub struct Words<'a> {
    /// In a quieter colour, before the rest.
    pub word: &'a str,
    pub text: &'a str,
}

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
    size: (i32, i32),
    spot: Cell<(i32, i32)>,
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
    let screen = window::screen_at(middle)?;
    let scale = window::scale_at(middle);
    let px = |v: f32| (v * scale).round() as i32;
    let whole = frame.w >= screen.all.w && frame.h >= screen.all.h;
    let area = if whole { screen.all } else { screen.work };
    let title = px(if whole { IN_FULL } else { BELOW_TITLE });
    Some((Near { app: frame, area, title, margin: px(MARGIN), ticklet }, scale))
}

/// The app counts, not its window.
fn name_of(app: HWND) -> String {
    match behind(app) {
        Seen::App(p) => p.exe.to_lowercase(),
        _ => String::new(),
    }
}

impl Pill {
    /// `clicked` runs if the user clicks it. False if there is nowhere to show it.
    pub fn show(self: &Rc<Self>, w: Words, at: At, stays: Duration, dark: bool, clicked: impl Fn() + 'static) -> bool {
        let Ok(p) = window::quietly(PillWindow::new) else { return false };
        p.set_word(w.word.into());
        p.set_text(w.text.into());
        p.set_dark(dark);
        p.set_still(!window::animations());
        let wide = p.get_full_width();
        let sized = |scale: f32| ((wide * scale).ceil() as i32, (HEIGHT * scale).round() as i32);
        let (home, size, spot) = match at {
            At::Near { app, place, ticklet } => {
                let Some((near, scale)) = near(app, ticklet) else { return false };
                let (name, size) = (name_of(app), sized(scale));
                let moved = self.moved.borrow().get(&name).copied();
                let px = |(x, y): (f32, f32)| ((x * scale).round() as i32, (y * scale).round() as i32);
                let spot = moved.map_or_else(|| near.spot(place, size), |by| near.moved_spot(px(by), size));
                (Some((name, near, scale)), size, spot)
            }
            At::Beside(r) => {
                let scale = window::scale_at((r.x + r.w / 2, r.y + r.h / 2));
                let size = sized(scale);
                let area = geometry::nearest(r, &window::work_areas()).unwrap_or(r);
                let spot = geometry::message_spot(r, size, area, (6.0 * scale) as i32);
                (None, size, (spot.x, spot.y))
            }
        };
        self.connect(&p, clicked);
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
        let new = Shown { window: p, home, size, spot: Cell::new(spot) };
        if let Some(old) = self.shown.replace(Some(new)) {
            popup::close(old.window);
        }
        self.after(stays, Self::close);
        true
    }

    fn connect(self: &Rc<Self>, p: &PillWindow, clicked: impl Fn() + 'static) {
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
        let weak = me.clone();
        p.on_released(move || {
            let Some(me) = weak.upgrade() else { return };
            me.follow.stop();
            if me.grip.release() == Some(Released::Click) {
                me.close();
                clicked();
            }
        });
        p.on_hovered(move |on| {
            let Some(me) = me.upgrade() else { return };
            if on {
                me.end.stop();
                // It may just be leaving.
                me.shown.borrow().iter().for_each(|s| s.window.set_shown(true));
            } else if !me.grip.is_moving() {
                me.after(LINGERS, Self::close);
            }
        });
    }

    fn press(self: &Rc<Self>) {
        let Some(r) = self.shown.borrow().as_ref().map(Shown::rect) else { return };
        self.end.stop();
        self.grip.press(window::cursor(), r);
        let me = Rc::downgrade(self);
        // Some moves are never reported: those that end at the same point of the moving window.
        self.follow.start(TimerMode::Repeated, FRAME, move || {
            if let Some(me) = me.upgrade() {
                me.drag();
            }
        });
    }

    fn drag(self: &Rc<Self>) {
        let pull = self.grip.pull(window::cursor(), window::button_held(), Instant::now(), DRAG_START);
        match pull {
            Pull::Nothing => {}
            Pull::Lost { .. } => {
                self.follow.stop();
                self.after(LINGERS, Self::close);
            }
            Pull::Moved { start, by, .. } => self.put((start.x + by.0, start.y + by.1)),
        }
    }

    /// The mouse has carried it here.
    fn put(&self, to: (i32, i32)) {
        let shown = self.shown.borrow();
        let Some(s) = shown.as_ref() else { return };
        let mut to = to;
        if let Some((app, near, scale)) = &s.home {
            let by = near.moved_by(to, s.size.0);
            to = near.moved_spot(by, s.size);
            let (x, y) = near.moved_by(to, s.size.0);
            self.moved.borrow_mut().insert(app.clone(), (x as f32 / scale, y as f32 / scale));
        }
        s.spot.set(to);
        if let Some(h) = window::handle(s.window.window()) {
            window::move_to(h, to.0, to.1);
        }
    }

    pub fn close(self: &Rc<Self>) {
        match self.shown.borrow().as_ref() {
            Some(s) => s.window.set_shown(false),
            None => return,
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
    fn rect(&self) -> Rect {
        let (x, y) = self.spot.get();
        Rect::new(x, y, self.size.0, self.size.1)
    }
}
