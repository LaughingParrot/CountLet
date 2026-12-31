//! The small message beside the widget. It leaves by itself.

use super::popup;
use crate::{win::{screens, shell, window}, LevelNote, MessageWindow};
use countlet_core::geometry::{self, Rect};
use slint::{ComponentHandle, Timer, TimerMode};
use std::{cell::{Cell, RefCell}, rc::Rc, time::Duration};

const STAYS: Duration = Duration::from_millis(2000);
/// There is more to read in one about an app.
const STAYS_LONG: Duration = Duration::from_millis(6000);
const FADES: Duration = Duration::from_millis(300);

/// What a message says.
pub enum Said<'a> {
    Text(&'a str),
    /// How TickLet finds its place in an app now.
    Level(LevelNote),
}

/// Whoever can say something to the user in a few words.
pub trait Speaker {
    fn say(&self, text: &str);
}

#[derive(Default)]
pub struct Message {
    window: RefCell<Option<MessageWindow>>,
    about_app: Cell<bool>,
    end: Timer,
}

impl Message {
    /// `beside` is what it belongs to, in physical pixels.
    pub fn show(self: &Rc<Self>, said: Said<'_>, dark: bool, beside: Rect, scale: f32) {
        let Ok(m) = window::quietly(MessageWindow::new) else { return };
        let stays = match said {
            Said::Text(t) => {
                m.set_text(t.into());
                STAYS
            }
            Said::Level(note) => {
                m.set_note(note);
                STAYS_LONG
            }
        };
        m.set_still(!shell::animations());
        m.set_dark(dark);
        let about_app = stays == STAYS_LONG;
        let spot = spot_of(&m, beside, scale);
        m.set_above(spot.y < beside.y);
        let shown = popup::show(&m, (spot.x, spot.y), |m, h| {
            window::make_floating(h, true);
            m.set_shown(true);
        });
        if !shown {
            return;
        }
        pretend!(also |d| d.message.replace(slint::ComponentHandle::as_weak(&m)));
        self.about_app.set(about_app);
        if let Some(old) = self.window.replace(Some(m)) {
            popup::close(old);
        }
        self.after(stays, Self::fade);
    }

    /// What was said about an app is over, because TickLet leaves it.
    pub fn end_about_app(&self) {
        if self.about_app.replace(false) {
            self.end.stop();
            if let Some(m) = self.window.take() {
                popup::close(m);
            }
        }
    }

    pub fn stay_beside(&self, beside: Rect, scale: f32) {
        let window = self.window.borrow();
        let Some(m) = window.as_ref().filter(|_| self.about_app.get()) else { return };
        if let Some(h) = window::handle(m.window()) {
            let spot = spot_of(m, beside, scale);
            window::move_to(h, spot.x, spot.y);
        }
    }

    /// Something more important comes to `at`. If this lies there, it goes beside `both`.
    pub fn make_way(&self, at: Rect, both: Rect, scale: f32) {
        let window = self.window.borrow();
        let Some(m) = window.as_ref() else { return };
        let Some(h) = window::handle(m.window()) else { return };
        if window::bounds(h).is_some_and(|r| geometry::overlap(r, at)) {
            let spot = spot_of(m, both, scale);
            window::move_to(h, spot.x, spot.y);
        }
    }

    fn fade(self: &Rc<Self>) {
        if let Some(m) = self.window.borrow().as_ref() {
            m.set_shown(false);
        }
        self.after(FADES, |m| {
            if let Some(w) = m.window.take() {
                popup::close(w);
            }
        });
    }

    fn after(self: &Rc<Self>, wait: Duration, then: fn(&Rc<Self>)) {
        let me = Rc::downgrade(self);
        self.end.start(TimerMode::SingleShot, wait, move || {
            if let Some(m) = me.upgrade() {
                then(&m);
            }
        });
    }
}

fn spot_of(m: &MessageWindow, beside: Rect, scale: f32) -> Rect {
    let px = |v: f32| (v * scale).round() as i32;
    let size = (px(m.get_full_width()), px(m.get_full_height()));
    let area = geometry::nearest(beside, &screens::work_areas()).unwrap_or(beside);
    geometry::message_spot(beside, size, area, (4.0 * scale) as i32)
}
