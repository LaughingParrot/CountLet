//! The card with a question or a note, in the lower right corner of a screen. There is one at a time.

use super::popup;
use crate::{
    win::{screens, window},
    CardWindow,
};
use countlet_core::geometry::Rect;
use slint::{Timer, TimerMode};
use std::{cell::RefCell, rc::Rc, time::Duration};

#[derive(Default)]
pub struct Card {
    window: RefCell<Option<CardWindow>>,
    end: Timer,
}

impl Card {
    /// The texts are its name, a detail and the two buttons. An empty button is left out. `then` gets true for the last one, the main button, and nothing if the card was closed. Without a time it stays until it is closed.
    pub fn show(
        self: &Rc<Self>,
        texts: [&str; 4],
        dark: bool,
        left: Option<(f32, bool)>,
        screen: Rect,
        time: Option<Duration>,
        then: impl Fn(Option<bool>) + 'static,
    ) {
        self.close();
        let Ok(c) = window::quietly(CardWindow::new) else { return };
        let [name, detail, first, second] = texts.map(Into::into);
        c.set_dark(dark);
        c.set_name(name);
        c.set_detail(detail);
        c.set_first(first);
        c.set_second(second);
        if let Some((left, warns)) = left {
            c.set_left(left);
            c.set_warns(warns);
        }
        let me = Rc::downgrade(self);
        c.on_answered(move |answer| {
            if let Some(me) = me.upgrade() {
                me.close();
                then(match answer {
                    0 => Some(false),
                    1 => Some(true),
                    _ => None,
                });
            }
        });
        let scale = screens::scale_at((screen.x + screen.w / 2, screen.y + screen.h / 2));
        let px = |v: f32| (v * scale).round() as i32;
        let (w, h) = (px(350.0), px(c.get_full_height()));
        let spot = (screen.x + screen.w - w - px(24.0), screen.y + screen.h - h - px(24.0));
        let shown = popup::show(&c, spot, move |_, h| {
            window::make_floating(h, false);
            window::round_corners(h);
            window::move_to(h, spot.0, spot.1);
        });
        if !shown {
            return;
        }
        pretend!(also |d| d.card.replace(slint::ComponentHandle::as_weak(&c)));
        self.window.replace(Some(c));
        let me = Rc::downgrade(self);
        if let Some(time) = time {
            self.end.start(TimerMode::SingleShot, time, move || {
                if let Some(me) = me.upgrade() {
                    me.close();
                }
            });
        }
    }

    /// The countdown in it goes on.
    pub fn count(&self, name: &str, left: f32) {
        if let Some(c) = self.window.borrow().as_ref() {
            c.set_name(name.into());
            c.set_left(left);
        }
    }

    pub fn set_dark(&self, dark: bool) {
        if let Some(c) = self.window.borrow().as_ref() {
            c.set_dark(dark);
        }
    }

    /// The mouse is on it.
    pub fn is_held(&self) -> bool {
        self.window.borrow().as_ref().is_some_and(|c| c.get_touched())
    }

    pub fn is_open(&self) -> bool {
        self.window.borrow().is_some()
    }

    pub fn close(&self) {
        self.end.stop();
        if let Some(c) = self.window.take() {
            popup::close(c);
        }
    }
}
