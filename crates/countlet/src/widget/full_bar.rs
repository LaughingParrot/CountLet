//! Apps in full screen that still show their title bar, such as an editor. The widget stays in it there.

use countlet_core::gaps::Bar;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    time::Duration,
};

/// Without an answer by then there is no bar.
const PATIENCE: Duration = Duration::from_millis(1500);
/// Another height, in physical pixels, is another thing than the bar from before.
const SAME: i32 = 3;

#[derive(Default)]
pub struct FullBars {
    shown: RefCell<BTreeSet<isize>>,
    /// The window that is being looked at, and since when.
    asked: Cell<Option<(isize, Duration)>>,
    /// The window that has none. It is not asked again while it fills the screen.
    without: Cell<isize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Known {
    Shown,
    Without,
    /// The answer is still to come.
    Asked,
    Nothing,
}

impl FullBars {
    pub fn known(&self, window: isize, now: Duration) -> Known {
        if self.shown.borrow().contains(&window) {
            return Known::Shown;
        }
        match self.asked.get().filter(|(w, _)| *w == window) {
            Some((_, since)) if now.saturating_sub(since) > PATIENCE => {
                self.has_none(window);
                Known::Without
            }
            Some(_) => Known::Asked,
            None if self.without.get() == window => Known::Without,
            None => Known::Nothing,
        }
    }

    pub fn ask(&self, window: isize, now: Duration) {
        self.asked.set(Some((window, now)));
    }

    pub fn is_shown(&self, window: isize) -> bool {
        self.shown.borrow().contains(&window)
    }

    pub fn is_asked(&self, window: isize) -> bool {
        self.asked.get().is_some_and(|(w, _)| w == window)
    }

    pub fn has_one(&self, window: isize) {
        self.asked.take();
        self.shown.borrow_mut().insert(window);
    }

    pub fn has_none(&self, window: isize) {
        self.asked.take();
        self.shown.borrow_mut().remove(&window);
        self.without.set(window);
    }

    /// This window fills the screen, or none does. What was found about others may be different the next time.
    pub fn is_about(&self, window: Option<isize>) {
        if Some(self.without.get()) != window {
            self.without.set(0);
        }
        if self.asked.get().is_some_and(|(w, _)| Some(w) != window) {
            self.asked.take();
        }
    }
}

/// Whether this is the bar that the window had before it filled the screen. The top of a film or of a website
/// can look like a bar, too.
pub fn is_same_bar(before: &Bar, now: &Bar) -> bool {
    before.dark == now.dark && (before.height - now.height).abs() <= SAME
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: Duration = Duration::from_secs(5);

    #[test]
    fn one_question_for_each_time_that_a_window_fills_the_screen() {
        let b = FullBars::default();
        assert_eq!(b.known(7, START), Known::Nothing);
        b.ask(7, START);
        assert_eq!((b.known(7, START), b.known(8, START)), (Known::Asked, Known::Nothing));
        b.has_none(7);
        assert_eq!(b.known(7, START), Known::Without);
        b.is_about(Some(7));
        assert_eq!(b.known(7, START), Known::Without, "still the same film");
        b.is_about(None);
        assert_eq!(b.known(7, START), Known::Nothing, "the next time is another one");
    }

    #[test]
    fn no_answer_means_no_bar() {
        let b = FullBars::default();
        b.ask(7, START);
        assert_eq!(b.known(7, START + PATIENCE), Known::Asked);
        assert_eq!(b.known(7, START + PATIENCE + Duration::from_millis(1)), Known::Without);
        assert!(!b.is_asked(7));
    }

    #[test]
    fn a_bar_is_remembered_while_another_app_is_in_front_and_until_it_is_gone() {
        let b = FullBars::default();
        b.ask(7, START);
        b.has_one(7);
        b.is_about(None);
        b.is_about(Some(9));
        assert_eq!(b.known(7, START), Known::Shown);
        b.has_none(7);
        assert_eq!((b.known(7, START), b.is_shown(7)), (Known::Without, false));
    }

    #[test]
    fn another_height_or_colour_is_no_title_bar() {
        let bar = |height, dark| Bar { width: 1920, top: 0, height, free: vec![(300, 900)], dark: Some(dark) };
        assert!(is_same_bar(&bar(35, true), &bar(35, true)) && is_same_bar(&bar(35, true), &bar(37, true)));
        assert!(!is_same_bar(&bar(41, true), &bar(56, true)) && !is_same_bar(&bar(35, true), &bar(35, false)));
    }
}
