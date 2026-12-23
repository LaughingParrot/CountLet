//! The pill of the regular reminder, near the top of the app in front.

use super::popup;
use crate::{win::window, SpentWindow};
use countlet_core::{care::in_words, geometry::Rect};
use slint::{ComponentHandle, SharedString, Timer, TimerMode};
use std::{cell::RefCell, rc::Rc, time::Duration};
use windows::Win32::Foundation::HWND;

/// It opens, stays and leaves. The leaving matches `spent.slint`.
const STAYS: Duration = Duration::from_millis(3400);
const LEAVES: Duration = Duration::from_millis(360);
/// Size of its window, as in `spent.slint`.
const SIZE: (f32, f32) = (420.0, 52.0);
/// Below the title bar of the app, which often holds the widget.
const BELOW_TITLE: f32 = 52.0;
const IN_FULL: f32 = 20.0;

#[derive(Default)]
pub struct Pill {
    window: RefCell<Option<SpentWindow>>,
    end: Timer,
}

/// Where it belongs: in the middle near the top of the app.
fn spot(app: Rect, area: Rect, size: (i32, i32), below: i32, margin: i32) -> (i32, i32) {
    let below = if app.h < size.1 + 2 * below { margin } else { below };
    let x = app.x + (app.w - size.0) / 2;
    let y = (app.y + below).min(area.y + area.h - size.1 - margin).max(area.y + margin);
    (x.min(area.x + area.w - size.0).max(area.x), y)
}

fn spot_over(app: HWND) -> Option<(i32, i32)> {
    let frame = window::frame(app).filter(|_| window::is_open(app))?;
    let middle = (frame.x + frame.w / 2, frame.y + frame.h / 2);
    let screen = window::screen_at(middle)?;
    let scale = window::scale_at(middle);
    let px = |v: f32| (v * scale).round() as i32;
    let whole = frame.w >= screen.all.w && frame.h >= screen.all.h;
    let area = if whole { screen.all } else { screen.work };
    let below = px(if whole { IN_FULL } else { BELOW_TITLE });
    Some(spot(frame, area, (px(SIZE.0), px(SIZE.1)), below, px(8.0)))
}

impl Pill {
    pub fn show(self: &Rc<Self>, secs: i64, app: HWND, dark: bool) {
        let Some(spot) = spot_over(app) else { return };
        self.after(STAYS, Self::close);
        let text: SharedString = in_words(secs).into();
        if let Some(p) = self.window.borrow().as_ref() {
            p.set_dark(dark);
            p.set_time(text);
            p.set_shown(true);
            if let Some(h) = window::handle(p.window()) {
                window::move_to(h, spot.0, spot.1);
            }
            return;
        }
        let Ok(p) = window::quietly(SpentWindow::new) else { return };
        p.set_time(text);
        p.set_dark(dark);
        p.set_still(!window::animations());
        let shown = popup::show(&p, spot, move |p, h| {
            // Clicks reach the app below.
            window::make_floating(h, true);
            window::move_to(h, spot.0, spot.1);
            p.set_shown(true);
        });
        if shown {
            self.window.replace(Some(p));
        }
    }

    pub fn close(self: &Rc<Self>) {
        let Some(p) = self.window.borrow().as_ref().map(ComponentHandle::clone_strong) else { return };
        p.set_shown(false);
        self.after(LEAVES, |me| {
            if let Some(p) = me.window.take() {
                popup::close(p);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pill_lies_in_the_middle_near_the_top() {
        let area = Rect::new(0, 0, 1920, 1032);
        let at = |app| spot(app, area, (420, 52), 52, 8);
        assert_eq!(at(Rect::new(0, 0, 1920, 1032)), (750, 52));
        assert_eq!(at(Rect::new(100, 200, 800, 600)), (290, 252));
        assert_eq!(at(Rect::new(100, 200, 800, 120)), (290, 208), "a low window");
        // Partly outside the screen it still can be read.
        assert_eq!(at(Rect::new(-700, -300, 800, 600)), (0, 8));
        assert_eq!(at(Rect::new(1700, 1000, 800, 600)), (1500, 972));
    }
}
