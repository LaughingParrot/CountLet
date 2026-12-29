//! The place of the widget in a title bar or in the taskbar.

use super::way::{Detour, Strip};
use crate::win::{bars, clock, window};
use countlet_core::{finding::Level, gaps::Bar, geometry::Rect};
use std::{
    cell::{Cell, RefCell},
    time::Duration,
};
use windows::Win32::Foundation::HWND;

/// The shortest and the longest way of a slide, in milliseconds, and how far the longest one goes.
const SLIDE: (f32, f32) = (200.0, 380.0);
const FAR: f32 = 1200.0;
/// With a detour, the part of the time after which it comes into sight again, and how long it takes to fade.
const TURN: f32 = 0.4;
const FADE: f32 = 0.35;

#[derive(Debug, Clone, PartialEq)]
pub struct Sitting {
    /// Zero once it is gone.
    pub window: isize,
    pub taskbar: bool,
    pub app: String,
    pub bar: Bar,
    /// From the right end of the bar to the right edge of the widget.
    pub off: i32,
    pub disc: bool,
    /// Compared with the floating widget.
    pub size: f32,
    /// How this place was found.
    pub by: Level,
    /// It lies in the taskbar without snapping, so it looks as it does while it floats.
    pub loose: bool,
}

#[derive(Clone, Copy)]
pub struct Slide {
    pub from: (i32, i32),
    pub start: Duration,
    pub lasts: Duration,
    /// Something is in the way.
    pub past: Option<Detour>,
}

/// It starts and ends gently.
fn mix(from: (i32, i32), to: (i32, i32), part: f32) -> (i32, i32) {
    let k = 1.0 - part * part * (3.0 - 2.0 * part);
    let one = |from: i32, to: i32| to + ((from - to) as f32 * k).round() as i32;
    (one(from.0, to.0), one(from.1, to.1))
}

impl Slide {
    /// How much of it can be seen, from 0 to 1.
    pub fn strength(&self) -> f32 {
        let part = self.part();
        match self.past {
            None => 1.0,
            Some(_) if part < TURN => (1.0 - part / FADE).max(0.0),
            Some(_) => ((part - TURN) / FADE).min(1.0),
        }
    }

    /// A longer way takes a little longer.
    pub fn time_for(far: f32) -> Duration {
        Duration::from_millis((SLIDE.0 + (SLIDE.1 - SLIDE.0) * (far / FAR).min(1.0)) as u64)
    }

    /// The part of its time that has passed.
    fn part(&self) -> f32 {
        (clock::now().saturating_sub(self.start).as_secs_f32() / self.lasts.as_secs_f32()).min(1.0)
    }

    pub fn is_over(&self) -> bool {
        self.part() >= 1.0
    }
}

#[derive(Default)]
pub struct Seat {
    sitting: RefCell<Option<Sitting>>,
    pub hopping: Cell<bool>,
    pub slide: Cell<Option<Slide>>,
}

pub fn hwnd(id: isize) -> HWND {
    HWND(id as *mut _)
}

/// The frame of the window or taskbar that holds the bar.
pub fn frame_of(id: isize, taskbar: bool) -> Option<Rect> {
    let h = hwnd(id);
    if taskbar {
        window::bounds(h)
    } else {
        window::frame(h).filter(|f| bars::is_suitable(h) || bars::is_open_app(h) && bars::is_whole_screen(*f))
    }
}

impl Sitting {
    /// Its bar on the screen, if it can still be seen.
    pub fn strip(&self) -> Option<Strip> {
        let f = frame_of(self.window, self.taskbar)?;
        Some(Strip { at: Rect::new(f.x, f.y + self.bar.top, f.w, self.bar.height), free: self.bar.free.clone() })
    }
}

impl Seat {
    pub fn get(&self) -> Option<Sitting> {
        self.sitting.borrow().clone()
    }

    /// A part of it, without a copy of everything.
    pub fn with<T>(&self, f: impl FnOnce(&Sitting) -> T) -> Option<T> {
        self.sitting.borrow().as_ref().map(f)
    }

    /// The window in whose title bar it sits.
    pub fn title_bar(&self) -> Option<HWND> {
        self.with(|s| (s.window != 0 && !s.taskbar).then(|| hwnd(s.window))).flatten()
    }

    pub fn take(&self) -> Option<Sitting> {
        self.sitting.take()
    }

    pub fn put(&self, s: Sitting) -> Option<Sitting> {
        self.sitting.replace(Some(s))
    }

    /// Its window is gone. The widget stays where it is until there is another place.
    pub fn lose_window(&self) {
        if let Some(s) = self.sitting.borrow_mut().as_mut() {
            s.window = 0;
        }
    }

    /// Nothing while floating.
    pub fn size(&self) -> Option<f32> {
        self.with(|s| s.size)
    }

    pub fn is_taken(&self) -> bool {
        self.sitting.borrow().is_some()
    }

    /// It has the look for a bar.
    pub fn is_snapped(&self) -> bool {
        self.with(|s| !s.loose).unwrap_or(false)
    }

    pub fn is_in(&self, window: isize) -> bool {
        self.with(|s| s.window) == Some(window)
    }

    /// It sits in a gap that is too narrow for the pill.
    pub fn must_be_disc(&self) -> bool {
        self.with(|s| s.disc).unwrap_or(false)
    }

    /// Whether the bar it sits in is dark.
    pub fn dark_bar(&self) -> Option<bool> {
        self.with(|s| s.bar.dark.unwrap_or_else(|| bars::has_dark_title(hwnd(s.window))))
    }

    pub fn taskbar(&self) -> Option<HWND> {
        self.with(|s| (s.window != 0 && s.taskbar).then(|| hwnd(s.window))).flatten()
    }

    /// Whether the taskbar that holds the widget has slid out of view.
    pub fn is_tucked(&self) -> bool {
        self.taskbar().and_then(window::bounds).is_some_and(bars::is_tucked)
    }

    /// Where the window is right now on its way to `end`.
    pub fn on_the_way(&self, end: (i32, i32)) -> (i32, i32) {
        let Some(s) = self.slide.get() else { return end };
        let part = s.part();
        match s.past {
            None => mix(s.from, end, part),
            Some(p) if part < TURN => mix(s.from, p.leave, part / TURN),
            Some(p) => mix(p.enter, end, (part - TURN) / (1.0 - TURN)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slide_starts_at_the_old_place_and_ends_at_the_new_one() {
        let s = Seat::default();
        assert_eq!(s.on_the_way((5, 6)), (5, 6));
        s.slide.set(Some(Slide { from: (1000, -50), start: clock::now(), lasts: Slide::time_for(0.0), past: None }));
        let (x, y) = s.on_the_way((0, 0));
        assert!((900..=1000).contains(&x) && (-50..=-45).contains(&y), "{x} {y}");
        s.slide.set(Some(Slide { from: (1000, -50), start: clock::now() - Duration::from_secs(1), lasts: Slide::time_for(FAR), past: None }));
        assert_eq!(s.on_the_way((0, 0)), (0, 0));
        assert!(s.slide.get().is_some_and(|s| s.is_over()));
    }

    #[test]
    fn a_seat_outlives_its_window() {
        let bar = Bar { width: 500, top: 0, height: 32, dark: Some(true), free: vec![(0, 300)] };
        let s = Seat::default();
        assert_eq!((s.size(), s.is_taken(), s.must_be_disc(), s.dark_bar()), (None, false, false, None));
        s.put(Sitting { window: 7, taskbar: false, app: "a".into(), bar, off: 10, disc: true, size: 0.6, by: Level::Ask, loose: false });
        assert!(s.is_in(7) && s.must_be_disc() && s.taskbar().is_none());
        s.lose_window();
        assert!(s.is_taken() && s.is_in(0) && !s.is_in(7));
        s.take();
        assert!(!s.is_in(0), "floating is no window either");
    }
}
