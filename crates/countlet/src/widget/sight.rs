//! How much of the widget may be seen right now.

use countlet_core::geometry::Rect;
use std::{
    cell::{Cell, RefCell},
    time::{Duration, Instant},
};

/// So long it stays fully visible after full screen has started.
const FULL_FADE: Duration = Duration::from_secs(3);
/// So long a shortcut brings it back.
const SHOWN: Duration = Duration::from_millis(1300);

/// The app that fills the widget's screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Full {
    pub window: isize,
    pub app: String,
    pub screen: Rect,
    pub since: Instant,
}

#[derive(Default)]
pub struct Sight {
    full: RefCell<Option<Full>>,
    /// The user works beside the widget.
    pub is_beside: Cell<bool>,
    /// Shown fully until then, after a shortcut.
    shown_until: Cell<Option<Instant>>,
}

impl Sight {
    pub fn enter(&self, full: Full) {
        self.full.replace(Some(full));
    }

    pub fn leave(&self) -> Option<Full> {
        self.full.take()
    }

    pub fn is_full(&self) -> bool {
        self.full.borrow().is_some()
    }

    pub fn full<T>(&self, f: impl FnOnce(&Full) -> T) -> Option<T> {
        self.full.borrow().as_ref().map(f)
    }

    pub fn show_for_a_moment(&self) {
        self.shown_until.set(Some(Instant::now() + SHOWN));
    }

    pub fn is_shown_for_a_moment(&self) -> bool {
        self.shown_until.get().is_some_and(|t| Instant::now() < t)
    }

    pub fn is_faint(&self) -> bool {
        let long = self.full(|f| f.since.elapsed() >= FULL_FADE).unwrap_or(false);
        (long && !self.is_shown_for_a_moment()) || self.is_beside.get()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faint_over_a_film_until_a_shortcut_is_used() {
        let s = Sight::default();
        let full = |since| Full { window: 1, app: "film".into(), screen: Rect::new(0, 0, 100, 100), since };
        s.enter(full(Instant::now()));
        assert!(s.is_full() && !s.is_faint(), "not at once");
        let Some(before) = Instant::now().checked_sub(FULL_FADE) else { return };
        s.enter(full(before));
        assert!(s.is_faint());
        s.show_for_a_moment();
        assert!(!s.is_faint());
        s.is_beside.set(true);
        assert!(s.is_faint(), "work beside it still counts");
        assert_eq!(s.leave().map(|f| f.window), Some(1));
        assert!(!s.is_full());
    }
}
