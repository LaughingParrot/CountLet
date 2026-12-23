//! The outline that shows where the widget would sit if it were dropped now.

use super::popup;
use crate::{win::window, GhostWindow};
use countlet_core::geometry::Rect;
use slint::{ComponentHandle, PhysicalPosition};
use std::cell::RefCell;

#[derive(Default)]
pub struct Ghost(RefCell<Option<GhostWindow>>);

impl Ghost {
    pub fn show(&self, r: Rect) {
        let fit = |g: &GhostWindow| {
            let scale = g.window().scale_factor();
            g.set_across(r.w as f32 / scale);
            g.set_high(r.h as f32 / scale);
        };
        if let Some(g) = self.0.borrow().as_ref() {
            fit(g);
            g.window().set_position(PhysicalPosition::new(r.x, r.y));
            return;
        }
        let Ok(g) = window::quietly(GhostWindow::new) else { return };
        fit(&g);
        popup::show(&g, (r.x, r.y), |_, h| window::make_floating(h, true));
        self.0.replace(Some(g));
    }

    pub fn hide(&self) {
        if let Some(g) = self.0.take() {
            popup::close(g);
        }
    }
}
