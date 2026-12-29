//! The blue area around the place where TickLet lands if it is dropped now.

use super::popup;
use crate::{win::window, GhostWindow};
use countlet_core::geometry::Rect;
use slint::{ComponentHandle, PhysicalPosition};
use std::cell::{Cell, RefCell};
use windows::Win32::Foundation::HWND;

/// So far it can be seen around TickLet.
const AROUND: f32 = 5.0;

#[derive(Default)]
pub struct Ghost {
    window: RefCell<Option<GhostWindow>>,
    /// The place that it is around.
    at: Cell<Option<Rect>>,
}

impl Ghost {
    /// It lies right below TickLet, so that the time stays easy to read.
    pub fn show(&self, r: Rect, ticklet: Option<HWND>, scale: f32) {
        if self.at.replace(Some(r)) == Some(r) {
            return;
        }
        let edge = (AROUND * scale).round() as i32;
        let r = Rect::new(r.x - edge, r.y - edge, r.w + 2 * edge, r.h + 2 * edge);
        let fit = |g: &GhostWindow| {
            g.set_across(r.w as f32 / scale);
            g.set_high(r.h as f32 / scale);
        };
        if let Some(g) = self.window.borrow().as_ref() {
            fit(g);
            g.window().set_position(PhysicalPosition::new(r.x, r.y));
            return;
        }
        let Ok(g) = window::quietly(GhostWindow::new) else { return };
        fit(&g);
        popup::show(&g, (r.x, r.y), move |_, h| {
            window::make_floating(h, true);
            if let Some(t) = ticklet {
                window::put_below(h, t);
            }
        });
        self.window.replace(Some(g));
    }

    pub fn hide(&self) {
        self.at.set(None);
        if let Some(g) = self.window.take() {
            popup::close(g);
        }
    }

    #[cfg(test)]
    pub fn at(&self) -> Option<Rect> {
        self.at.get()
    }
}
