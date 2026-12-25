//! The card with a question or a note, in the lower right corner of a screen. There is one at a time.

use super::popup;
use crate::{
    win::{toast, screens, window},
    CardWindow,
};
use countlet_core::geometry::Rect;
use slint::{Timer, TimerMode};
use std::{cell::RefCell, rc::Rc, time::Duration};

#[derive(Default)]
pub struct Card {
    window: RefCell<Option<CardWindow>>,
    end: Timer,
    /// Goes to the notification centre if nobody answers.
    missed: RefCell<Option<[String; 2]>>,
}

impl Card {
    /// The texts are its name, a detail and the two buttons. An empty button is left out. `then` gets true for the last one, the main button, and nothing if the card was closed.
    pub fn show(
        self: &Rc<Self>,
        texts: [&str; 4],
        dark: bool,
        screen: Rect,
        time: Duration,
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
        self.end.start(TimerMode::SingleShot, time, move || {
            if let Some(me) = me.upgrade() {
                me.time_over();
            }
        });
    }

    /// What to keep in the notification centre if the open card is not answered.
    pub fn keep_if_missed(&self, title: String, text: String) {
        self.missed.replace(Some([title, text]));
    }

    pub fn is_open(&self) -> bool {
        self.window.borrow().is_some()
    }

    pub fn close(&self) {
        self.missed.take();
        self.end.stop();
        if let Some(c) = self.window.take() {
            popup::close(c);
        }
    }

    fn time_over(&self) {
        let missed = self.missed.take();
        self.close();
        if let Some([title, text]) = missed.filter(|_| toast::is_ready()) {
            let note = toast::Note { tag: "missed", title: &title, text: &text, buttons: ["", ""], silent: true };
            let _ = toast::show(&note);
        }
    }
}
