//! The screens of a break: one covers each monitor, and one of them has the buttons.

use super::popup;
use crate::{
    win::{call, keep_keys, screens, window},
    RestWindow,
};
use slint::{ComponentHandle, PhysicalSize};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use windows::Win32::Foundation::HWND;

/// How a break ends early.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Early {
    Skip,
    Later,
}

#[derive(Default)]
pub struct RestScreens {
    all: RefCell<Vec<RestWindow>>,
    /// The window that had the keyboard before.
    before: Cell<Option<HWND>>,
    covering: Cell<Option<call::Covering>>,
}

impl RestScreens {
    /// Covers every monitor. False if not even one could be covered, and in every call.
    /// `again` says when the break comes back that is put off.
    pub fn open(&self, again: &str, ends: Rc<dyn Fn(Early)>) -> bool {
        if call::is_on() {
            return false;
        }
        self.shut();
        if self.before.get().is_none() && !window::ours_in_front() {
            self.before.set(Some(window::front_window()));
        }
        for (i, screen) in screens::screens().into_iter().enumerate() {
            let Ok(w) = window::quietly(RestWindow::new) else { continue };
            let (main, r) = (i == 0, screen.all);
            w.set_main(main);
            w.set_again(again.into());
            let tell = |early| {
                let ends = ends.clone();
                move || ends(early)
            };
            w.on_skip(tell(Early::Skip));
            w.on_later(tell(Early::Later));
            w.window().set_size(PhysicalSize::new(r.w as u32, r.h as u32));
            let shown = popup::show(&w, (r.x, r.y), move |_, h| {
                window::cover_screen(h, r);
                if main {
                    // Most games pause themselves when they lose the keyboard.
                    window::take_keyboard(h);
                }
            });
            if shown {
                pretend!(also |d| d.rests.borrow_mut().push(w.as_weak()));
                self.all.borrow_mut().push(w);
            }
        }
        if self.is_open() {
            keep_keys::start();
            self.covering.set(Some(call::Covering::new()));
        }
        self.is_open()
    }

    pub fn is_open(&self) -> bool {
        !self.all.borrow().is_empty()
    }

    /// The time that is left, and the part of the break that is over.
    pub fn show(&self, left: &str, part: f32) {
        self.all.borrow().iter().for_each(|w| {
            w.set_left(left.into());
            w.set_part(part);
        });
    }

    /// Another window can still come to the front, for example with a gesture on the touchpad. That is taken back.
    pub fn hold(&self) {
        if window::ours_in_front() {
            return;
        }
        for w in self.all.borrow().iter() {
            let Some(h) = window::handle(w.window()) else { continue };
            window::raise(h);
            if w.get_main() {
                window::take_keyboard(h);
            }
        }
    }

    fn shut(&self) {
        self.all.take().into_iter().for_each(popup::close);
    }

    pub fn close(&self) {
        keep_keys::end();
        self.covering.take();
        // The user goes on where they were.
        if let Some(before) = self.before.take().filter(|h| self.is_open() && window::is_open(*h)) {
            window::give_back(before);
        }
        self.shut();
    }
}
