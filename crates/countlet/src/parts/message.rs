//! The small message beside the widget. It leaves by itself.

use super::popup;
use crate::{win::{screens, shell, window}, LevelNote, MessageWindow};
use countlet_core::geometry::{self, Rect};
use slint::{Timer, TimerMode};
use std::{cell::RefCell, rc::Rc, time::Duration};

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
        let px = |v: f32| (v * scale).round() as i32;
        let size = (px(m.get_full_width()), px(m.get_full_height()));
        let area = geometry::nearest(beside, &screens::work_areas()).unwrap_or(beside);
        let spot = geometry::message_spot(beside, size, area, (4.0 * scale) as i32);
        m.set_above(spot.y < beside.y);
        let shown = popup::show(&m, (spot.x, spot.y), |m, h| {
            window::make_floating(h, true);
            m.set_shown(true);
        });
        if !shown {
            return;
        }
        pretend!(also |d| d.message.replace(slint::ComponentHandle::as_weak(&m)));
        if let Some(old) = self.window.replace(Some(m)) {
            popup::close(old);
        }
        self.after(stays, Self::fade);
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
