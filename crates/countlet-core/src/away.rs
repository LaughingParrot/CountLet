//! Staying out of the way: when to fade, and where to go.

use crate::geometry::{keep_visible, Rect};
use std::time::Duration;

/// Passing by on the way somewhere else does not count.
const FADE_AFTER: Duration = Duration::from_millis(600);
const BACK_AFTER: Duration = Duration::from_millis(1000);
/// Work beside the widget for this long makes it look for a better place.
const MOVE_AFTER: Duration = Duration::from_secs(6);
const STILL_OWED: Duration = Duration::from_secs(10);

/// Follows whether the user works right beside the widget.
#[derive(Debug, Clone, Copy, Default)]
pub struct Beside {
    faint: bool,
    /// Since when the opposite of `faint` has been true.
    change: Option<Duration>,
    since: Option<Duration>,
    /// Until then it may still move after such work, once the mouse has left.
    owed: Option<Duration>,
}

impl Beside {
    /// Gives whether the widget should be faint. `now` never goes backwards.
    pub fn look(&mut self, beside: bool, now: Duration) -> bool {
        if beside == self.faint {
            self.change = None;
        } else {
            let start = *self.change.get_or_insert(now);
            let wait = if beside { FADE_AFTER } else { BACK_AFTER };
            if now.saturating_sub(start) >= wait {
                self.faint = beside;
                self.change = None;
                self.since = beside.then_some(start);
            }
        }
        if self.since.is_some_and(|s| now.saturating_sub(s) >= MOVE_AFTER) {
            self.owed = Some(now + STILL_OWED);
        }
        self.faint
    }

    /// The user has worked here for a while, so moving would help.
    pub fn should_move(&self, now: Duration) -> bool {
        self.owed.is_some_and(|until| now < until)
    }
}

/// The mouse is close to the widget but not on it: there it wants to use it. The text cursor counts behind it as well.
pub fn is_beside(widget: Rect, point: (i32, i32), margin: i32) -> bool {
    widget.contains(point, margin) && !widget.contains(point, 0)
}

/// In the middle, where a film or a game has its picture.
fn in_the_middle(widget: Rect, screen: Rect) -> bool {
    let inner = Rect::new(screen.x + screen.w / 10, screen.y + screen.h / 10, screen.w * 4 / 5, screen.h * 4 / 5);
    inner.contains((widget.x + widget.w / 2, widget.y + widget.h / 2), 0)
}

/// Where the widget sits over a full-screen app: where the user put it for this app, or where it is,
/// unless that is in the middle. A remembered spot is the distance from the top right corner.
pub fn full_screen_spot(widget: Rect, screen: Rect, remembered: Option<(i32, i32)>, margin: i32) -> Rect {
    let at = |(x, y): (i32, i32)| Rect { x: screen.x + screen.w - x - widget.w, y: screen.y + y, ..widget };
    let wanted = match remembered {
        Some(spot) => at(spot),
        None if in_the_middle(widget, screen) => at((margin, margin)),
        None => widget,
    };
    keep_visible(wanted, &[screen])
}

/// The opposite: what to remember.
pub fn spot_in(widget: Rect, screen: Rect) -> (i32, i32) {
    ((screen.x + screen.w - widget.x - widget.w).max(0), (widget.y - screen.y).max(0))
}

/// The closest plain place at least `far` away from `busy`, looking at a picture of the screen.
/// `pixels` holds rows of `width`; every size is in its pixels. Gives the top left corner.
pub fn quiet_spot(
    pixels: &[u32], width: usize, size: (usize, usize), from: (i32, i32), busy: &[(i32, i32)], far: i32,
) -> Option<(i32, i32)> {
    const STEP: usize = 4;
    let rows = pixels.len().checked_div(width)?;
    let (w, h) = size;
    if w == 0 || h == 0 || w > width || h > rows {
        return None;
    }
    let away = |x: usize, y: usize, (bx, by): (i32, i32), d: i32| {
        let r = Rect::new(x as i32, y as i32, w as i32, h as i32);
        !r.contains((bx, by), d)
    };
    let plain = |x: usize, y: usize| {
        let first = pixels[y * width + x];
        (y..y + h).all(|y| pixels[y * width + x..][..w].iter().all(|p| crate::gaps::alike(*p, first)))
    };
    let mut places: Vec<(usize, usize)> = (0..=rows - h)
        .step_by(STEP)
        .flat_map(|y| (0..=width - w).step_by(STEP).map(move |x| (x, y)))
        .filter(|&(x, y)| busy.iter().all(|b| away(x, y, *b, far)))
        .collect();
    let distance = |&(x, y): &(usize, usize)| {
        let (dx, dy) = (x as i64 - i64::from(from.0), y as i64 - i64::from(from.1));
        dx * dx + dy * dy
    };
    places.sort_by_key(distance);
    places.into_iter().find(|&(x, y)| plain(x, y)).map(|(x, y)| (x as i32, y as i32))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect::new(1920, 0, 1600, 900);

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn fades_after_a_moment_and_comes_back_after_a_longer_one() {
        let mut b = Beside::default();
        assert!(!b.look(true, ms(0)));
        assert!(!b.look(true, ms(400)));
        assert!(!b.look(false, ms(500)), "only passing by");
        assert!(!b.look(true, ms(900)));
        assert!(b.look(true, ms(1500)));
        assert!(b.look(false, ms(2000)));
        assert!(b.look(true, ms(2900)), "back at once, so it stays faint");
        assert!(b.look(false, ms(3000)));
        assert!(!b.look(false, ms(4000)));
    }

    #[test]
    fn moves_only_after_long_work() {
        let mut b = Beside::default();
        b.look(true, ms(0));
        assert!(!b.should_move(ms(90_000)), "not known yet");
        b.look(true, ms(600));
        b.look(true, ms(5999));
        assert!(!b.should_move(ms(5999)));
        b.look(true, ms(6000));
        assert!(b.should_move(ms(6000)));
        b.look(false, ms(7000));
        b.look(false, ms(8000));
        assert!(b.should_move(ms(9000)), "the mouse has just left");
        assert!(!b.should_move(ms(90_000)));
    }

    #[test]
    fn beside_is_not_on_top() {
        let w = Rect::new(100, 100, 120, 44);
        assert!(is_beside(w, (90, 110), 40) && is_beside(w, (150, 180), 40));
        assert!(!is_beside(w, (150, 120), 40) && !is_beside(w, (20, 110), 40));
    }

    #[test]
    fn over_a_film_it_leaves_the_middle() {
        let at = |x, y| Rect::new(x, y, 120, 44);
        assert_eq!(full_screen_spot(at(2700, 400), SCREEN, None, 24), at(3376, 24));
        assert_eq!(full_screen_spot(at(1930, 850), SCREEN, None, 24), at(1930, 850));
        let kept = spot_in(at(2700, 400), SCREEN);
        assert_eq!(kept, (700, 400));
        assert_eq!(full_screen_spot(at(3376, 24), SCREEN, Some(kept), 24), at(2700, 400));
        // Remembered on a much larger screen.
        assert_eq!(full_screen_spot(at(2700, 400), SCREEN, Some((9000, 9000)), 24), at(1920, 856));
    }

    #[test]
    fn finds_the_closest_plain_place() {
        // 200 x 100, busy in the left half.
        let busy = |x: usize, y: usize| if x < 100 && (x + y).is_multiple_of(3) { 0xFF_FFFF } else { 0x20_2020 };
        let p: Vec<u32> = (0..100).flat_map(|y| (0..200).map(move |x| busy(x, y))).collect();
        assert_eq!(quiet_spot(&p, 200, (30, 11), (20, 40), &[], 0), Some((100, 40)));
        let (x, y) = quiet_spot(&p, 200, (30, 11), (20, 40), &[(110, 45)], 20).unwrap();
        assert!(!Rect::new(x, y, 30, 11).contains((110, 45), 20));
        assert_eq!(quiet_spot(&p, 200, (150, 11), (20, 40), &[], 0), None);
        assert_eq!(quiet_spot(&p, 200, (30, 11), (20, 40), &[(150, 50)], 500), None);
        for (w, size) in [(200, (0, 5)), (200, (201, 5)), (200, (5, 101)), (0, (5, 5))] {
            assert_eq!(quiet_spot(&p, w, size, (0, 0), &[], 0), None);
        }
    }
}
