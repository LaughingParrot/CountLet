//! Tells a click from a move, and how far the mouse carries the widget.

use countlet_core::geometry::Rect;
use std::{
    cell::RefCell,
    time::{Duration, Instant},
};

/// A release normally arrives at once. After this long it is lost, for example to a lock screen.
const RELEASE_LOST: Duration = Duration::from_millis(150);

struct Press {
    mouse: (i32, i32),
    shape: Rect,
    moving: bool,
    /// The mouse, when the widget last followed it.
    at: (i32, i32),
    /// When the button was first seen up although no release had arrived.
    up_since: Option<Instant>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Pull {
    Nothing,
    /// The button is up, but Windows never said so.
    Lost { moving: bool },
    /// `start` is where the widget was when it was pressed.
    Moved { start: Rect, by: (i32, i32), picked_up: bool },
}

#[derive(Debug, PartialEq, Eq)]
pub enum Released {
    Click,
    Move,
}

#[derive(Default)]
pub struct Grip(RefCell<Option<Press>>);

impl Grip {
    pub fn press(&self, mouse: (i32, i32), shape: Rect) {
        self.0.replace(Some(Press { mouse, shape, moving: false, at: mouse, up_since: None }));
    }

    /// It is in the hand already.
    pub fn hold(&self, mouse: (i32, i32), shape: Rect) {
        self.0.replace(Some(Press { mouse, shape, moving: true, at: mouse, up_since: None }));
    }

    pub fn is_pressed(&self) -> bool {
        self.0.borrow().is_some()
    }

    /// The mouse carries the widget.
    pub fn is_moving(&self) -> bool {
        self.0.borrow().as_ref().is_some_and(|p| p.moving)
    }

    /// Looks where the mouse is. A move begins once it is more than `far` away.
    pub fn pull(&self, mouse: (i32, i32), button_held: bool, now: Instant, far: i32) -> Pull {
        let mut press = self.0.borrow_mut();
        let Some(p) = press.as_mut() else { return Pull::Nothing };
        if button_held {
            p.up_since = None;
        } else if now.duration_since(*p.up_since.get_or_insert(now)) > RELEASE_LOST {
            let moving = p.moving;
            *press = None;
            return Pull::Lost { moving };
        }
        if std::mem::replace(&mut p.at, mouse) == mouse {
            return Pull::Nothing;
        }
        let by = (mouse.0 - p.mouse.0, mouse.1 - p.mouse.1);
        let picked_up = !p.moving && by.0.abs().max(by.1.abs()) > far;
        p.moving |= picked_up;
        if p.moving { Pull::Moved { start: p.shape, by, picked_up } } else { Pull::Nothing }
    }

    /// Nothing if it was not pressed, or the release was already given up.
    pub fn release(&self) -> Option<Released> {
        self.0.take().map(|p| if p.moving { Released::Move } else { Released::Click })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHAPE: Rect = Rect { x: 10, y: 20, w: 100, h: 44 };

    #[test]
    fn a_small_movement_is_still_a_click() {
        let (g, now) = (Grip::default(), Instant::now());
        assert_eq!(g.pull((5, 5), true, now, 4), Pull::Nothing, "not pressed");
        g.press((50, 50), SHAPE);
        assert_eq!(g.pull((54, 46), true, now, 4), Pull::Nothing);
        assert!(g.is_pressed() && !g.is_moving());
        assert_eq!(g.release(), Some(Released::Click));
        assert_eq!(g.release(), None);
    }

    #[test]
    fn a_move_begins_once_and_goes_on_when_the_mouse_comes_back() {
        let (g, now) = (Grip::default(), Instant::now());
        g.press((50, 50), SHAPE);
        assert_eq!(g.pull((55, 50), true, now, 4), Pull::Moved { start: SHAPE, by: (5, 0), picked_up: true });
        assert_eq!(g.pull((55, 50), true, now, 4), Pull::Nothing, "the mouse stands still");
        assert_eq!(g.pull((51, 50), true, now, 4), Pull::Moved { start: SHAPE, by: (1, 0), picked_up: false });
        assert!(g.is_moving());
        assert_eq!(g.release(), Some(Released::Move));
        assert!(!g.is_moving());
    }

    #[test]
    fn a_lost_release_ends_it_after_a_moment() {
        let (g, now) = (Grip::default(), Instant::now());
        let after = |ms| now + Duration::from_millis(ms);
        g.press((50, 50), SHAPE);
        g.pull((90, 50), true, now, 4);
        assert!(matches!(g.pull((91, 50), false, now, 4), Pull::Moved { .. }), "the release may still come");
        assert_eq!(g.pull((91, 50), false, after(100), 4), Pull::Nothing);
        assert_eq!(g.pull((91, 50), true, after(140), 4), Pull::Nothing, "held again");
        assert_eq!(g.pull((91, 50), false, after(200), 4), Pull::Nothing);
        assert_eq!(g.pull((91, 50), false, after(351), 4), Pull::Lost { moving: true });
        assert!(!g.is_pressed());
    }
}
