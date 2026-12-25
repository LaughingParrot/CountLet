//! The small message beside the widget. It leaves by itself.

use super::popup;
use crate::{win::{screens, window}, MessageWindow};
use countlet_core::geometry::{self, Rect};
use slint::{Timer, TimerMode};
use std::{cell::RefCell, rc::Rc, time::Duration};

const STAYS: Duration = Duration::from_millis(2000);
const FADES: Duration = Duration::from_millis(300);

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
    pub fn show(self: &Rc<Self>, text: &str, dark: bool, beside: Rect, scale: f32) {
        let Ok(m) = window::quietly(MessageWindow::new) else { return };
        m.set_text(text.into());
        m.set_dark(dark);
        let px = |v: f32| (v * scale).round() as i32;
        let size = (px(m.get_full_width()), px(32.0));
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
        self.after(STAYS, Self::fade);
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
