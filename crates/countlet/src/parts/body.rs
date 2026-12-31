//! The window of the widget: the digits it shows, and its shape, size and place on the screen.

use crate::{
    win::window,
    WidgetState, WidgetWindow,
};
use countlet_core::{
    engine::View,
    format::time_text,
    geometry::{Anchor, Rect},
};
use slint::{ComponentHandle, Model, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};
use windows::Win32::Foundation::HWND;

/// Room for "100:00:00". Unused places stay empty, so digits keep their place from the right.
const PLACES: usize = 9;
const HEIGHT: f32 = 44.0;
/// Matches `unit-w` in `widget.slint`.
const UNIT: f32 = 27.0;

pub struct Body {
    pub ui: WidgetWindow,
    digits: Rc<VecModel<SharedString>>,
    /// The visible shape at its full width, in physical pixels.
    shape: Cell<Rect>,
    outline: RefCell<Vec<(Rect, i32)>>,
    outline_end: Timer,
}

impl Body {
    pub fn new() -> Result<Rc<Body>, slint::PlatformError> {
        let ui = window::quietly(WidgetWindow::new)?;
        let digits = Rc::new(VecModel::from(vec![SharedString::new(); PLACES]));
        ui.set_digits(ModelRc::from(digits.clone()));
        Ok(Rc::new(Body {
            ui,
            digits,
            shape: Cell::new(Rect::new(0, 0, 0, 0)),
            outline: RefCell::default(),
            outline_end: Timer::default(),
        }))
    }

    pub fn show_time(&self, v: &View, stopwatch: bool) {
        let text = time_text(v.secs);
        let count = text.digits.chars().count();
        let padded = std::iter::repeat_n(SharedString::new(), PLACES.saturating_sub(count))
            .chain(text.digits.chars().skip(count.saturating_sub(PLACES)).map(SharedString::from));
        for (i, c) in padded.enumerate() {
            if self.digits.row_data(i).as_ref() != Some(&c) {
                self.digits.set_row_data(i, c);
            }
        }
        self.ui.set_time_width(time_width(&text.digits));
        self.ui.set_unit(text.unit.into());
        // Steps of half a degree: smaller ones cannot be seen and would only cause drawing.
        self.ui.set_fraction((v.fraction * 720.0).round() / 720.0);
        self.ui.set_low(v.low);
        self.ui.set_stopwatch(stopwatch);
        self.ui.set_alerting(v.alerting);
        self.ui.set_state(v.state.into());
        let last = v.final_time.map(time_text).map(|t| format!("{} {}", t.digits, t.unit).trim_end().to_string());
        self.ui.set_final_text(last.unwrap_or_default().into());
    }

    pub fn scale(&self) -> f32 {
        self.ui.window().scale_factor()
    }

    pub fn px(&self, logical: f32) -> i32 {
        (logical * self.scale()).round() as i32
    }

    pub fn handle(&self) -> Option<HWND> {
        window::handle(self.ui.window())
    }

    pub fn size_at(&self, size: f32, disc: bool, quiet: bool) -> (i32, i32) {
        let w = if disc { HEIGHT } else { self.pill_width() - self.narrower(quiet) };
        (self.px(w * size), self.px(HEIGHT * size))
    }

    /// Matches `plain-w` in `widget.slint`.
    fn narrower(&self, quiet: bool) -> f32 {
        match (quiet, self.ui.get_minimal()) {
            (false, _) => 0.0,
            (true, true) => 16.0,
            (true, false) => 33.0,
        }
    }

    /// With the dot, at the size of the floating widget.
    pub fn pill_width(&self) -> f32 {
        63.0 + self.ui.get_time_width() + if self.ui.get_unit().is_empty() { 0.0 } else { UNIT }
    }

    /// The visible shape, in physical pixels.
    pub fn shape(&self) -> Rect {
        self.shape.get()
    }

    pub fn set_shape(&self, r: Rect) {
        self.shape.set(r);
    }

    pub fn put(&self, r: Rect, edge: Anchor) {
        self.shape.set(r);
        self.ui.set_left(edge == Anchor::Left);
    }

    pub fn anchor(&self) -> Anchor {
        if self.ui.get_left() {
            Anchor::Left
        } else {
            Anchor::Right
        }
    }

    /// Of the whole window. Asking the window itself would give the old size until it has worked through a new one.
    pub fn window_size(&self) -> (i32, i32) {
        (self.px(self.ui.get_across()), self.px(self.ui.get_down()))
    }

    /// Top left of the window for a shape at `r`.
    pub fn window_spot(&self, r: Rect) -> (i32, i32) {
        let side = self.px(self.ui.get_side());
        let x = match self.anchor() {
            Anchor::Left => r.x - side,
            Anchor::Right => r.x + r.w + side - self.window_size().0,
        };
        // The middle of the shape always has the same height in the window.
        (x, r.y + r.h / 2 - self.px(self.ui.get_middle()))
    }

    /// How far below the top of its shape it is really drawn, in parts of a pixel. The window lies on whole ones.
    pub fn drawn_below(&self, size: f32) -> f32 {
        let r = self.shape();
        let in_window = (self.ui.get_middle() - HEIGHT * size / 2.0) * self.scale();
        (self.window_spot(r).1 - r.y) as f32 + in_window
    }

    /// Where the widget can be clicked and drawn, relative to its window.
    fn outline(&self, (w, h): (i32, i32)) -> Vec<(Rect, i32)> {
        let ui = &self.ui;
        let left = match self.anchor() {
            Anchor::Left => self.px(ui.get_side()),
            Anchor::Right => self.window_size().0 - self.px(ui.get_side()) - w,
        };
        // Enough for the double pulse and the shadow, or for the glow of an alert.
        let glows = ui.get_state() == WidgetState::TimeUp || ui.get_alerting();
        let breathes = ui.get_breathes() && ui.get_state() == WidgetState::Running;
        let edge = self.px(if glows { 17.0 } else if breathes { 11.0 } else { 5.0 } * ui.get_largest().max(1.0));
        let top = self.px(ui.get_middle()) - h / 2;
        let body = Rect::new(left - edge, top - edge, w + 2 * edge, h + 2 * edge);
        let mut shapes = vec![(body, body.h / 2)];
        if ui.get_label() {
            let label = (self.px(ui.get_label_w() + 2.0), self.px(22.0));
            let r = Rect::new(left + (w - label.0) / 2, top + h + self.px(3.0), label.0, label.1);
            shapes.push((r, r.h / 2));
        }
        shapes
    }

    /// While the shape changes, both the old and the new outline stay visible. `size` is the one it ends with.
    pub fn update_outline(self: &Rc<Self>, size: (i32, i32)) {
        let Some(h) = self.handle() else { return };
        let new = self.outline(size);
        let old = self.outline.replace(new.clone());
        if old == new {
            return;
        }
        window::set_outline(h, &[old, new].concat());
        self.ui.set_redraw(!self.ui.get_redraw());
        let me = Rc::downgrade(self);
        self.outline_end.start(TimerMode::SingleShot, Duration::from_millis(400), move || {
            if let Some(b) = me.upgrade() {
                window::set_outline(h, &b.outline.borrow());
                // Windows may drop what was drawn when the outline changes.
                b.ui.set_redraw(!b.ui.get_redraw());
            }
        });
    }
}

/// Matches the character widths in `widget.slint`.
fn time_width(digits: &str) -> f32 {
    digits.chars().map(|c| if c == ':' { 6.5 } else { 13.2 }).sum()
}
