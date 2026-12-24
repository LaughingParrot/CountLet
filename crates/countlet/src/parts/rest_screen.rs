//! The screens of a break: one covers each monitor, and one of them has the buttons.

use super::popup;
use crate::{win::window, RestWindow};
use slint::{ComponentHandle, PhysicalSize};
use std::{cell::RefCell, rc::Rc};

/// How a break ends early.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Early {
    Skip,
    Later,
}

#[derive(Default)]
pub struct RestScreens(RefCell<Vec<RestWindow>>);

impl RestScreens {
    /// Covers every monitor. False if not even one could be covered.
    pub fn open(&self, ends: Rc<dyn Fn(Early)>) -> bool {
        self.close();
        for (i, screen) in window::screens().into_iter().enumerate() {
            let Ok(w) = window::quietly(RestWindow::new) else { continue };
            let (main, r) = (i == 0, screen.all);
            w.set_main(main);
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
                    window::focus(h);
                }
            });
            if shown {
                pretend!(also |d| d.rests.borrow_mut().push(w.as_weak()));
                self.0.borrow_mut().push(w);
            }
        }
        self.is_open()
    }

    pub fn is_open(&self) -> bool {
        !self.0.borrow().is_empty()
    }

    /// The time that is left, and the part of the break that is over.
    pub fn show(&self, left: &str, part: f32) {
        self.0.borrow().iter().for_each(|w| {
            w.set_left(left.into());
            w.set_part(part);
        });
    }

    pub fn close(&self) {
        self.0.take().into_iter().for_each(popup::close);
    }
}
