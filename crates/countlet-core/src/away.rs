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

/// Where it may go when the title bar has no room, or isn't wanted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ways {
    pub side: bool,
    pub corner: bool,
    /// At least so far from the mouse and the text cursor.
    pub far: i32,
    /// Kept free around it.
    pub margin: i32,
}

/// A place for the widget where it covers no work, far away from everything in `busy`: beside the window in
/// use, on the bare desktop, or else in the corner of the screen that is farthest away. CountLet knows only where windows
/// begin and end, not what is in them.
pub fn quiet_place(widget: Rect, area: Rect, front: Rect, others: &[Rect], busy: &[(i32, i32)], ways: Ways) -> Option<Rect> {
    let Ways { far, margin, .. } = ways;
    let (right, bottom) = (area.x + area.w - margin - widget.w, area.y + area.h - margin - widget.h);
    let (left, top) = (area.x + margin, area.y + margin);
    let at = |x, y| Rect { x, y, ..widget };
    let quiet = |r: &Rect| busy.iter().all(|b| !r.contains(*b, far));
    let inside = |r: &Rect| (left..=right).contains(&r.x) && (top..=bottom).contains(&r.y);
    let bare = |r: &Rect| others.iter().chain([&front]).all(|o| !overlap(r, o, margin));
    let sides = [front.x + front.w + margin, front.x - margin - widget.w];
    let heights = [widget.y.clamp(top.min(bottom), bottom.max(top)), top, bottom];
    let beside = sides.into_iter().flat_map(|x| heights.map(|y| at(x, y))).find(|r| ways.side && inside(r) && bare(r) && quiet(r));
    let distance = |r: &Rect| {
        let middle = (r.x + r.w / 2, r.y + r.h / 2);
        let to = |b: &(i32, i32)| i64::from(b.0 - middle.0).pow(2) + i64::from(b.1 - middle.1).pow(2);
        busy.iter().map(to).min().unwrap_or(i64::MAX)
    };
    let corners = [at(right, top), at(left, top), at(right, bottom), at(left, bottom)];
    beside.or_else(|| corners.into_iter().filter(|r| ways.corner && inside(r) && quiet(r)).max_by_key(distance))
}

/// Whether two things are closer than `margin`.
fn overlap(a: &Rect, b: &Rect, margin: i32) -> bool {
    a.x < b.x + b.w + margin && b.x < a.x + a.w + margin && a.y < b.y + b.h + margin && b.y < a.y + a.h + margin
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

    const ALL: Ways = Ways { side: true, corner: true, far: 160, margin: 12 };
    const DESK: Rect = Rect::new(-1920, 0, 1920, 1040);

    fn place(widget: (i32, i32), front: Rect, others: &[Rect], busy: &[(i32, i32)]) -> Option<(i32, i32)> {
        let widget = Rect::new(widget.0, widget.1, 120, 44);
        quiet_place(widget, DESK, front, others, busy, ALL).map(|r| (r.x, r.y))
    }

    #[test]
    fn beside_the_window_there_is_only_the_desktop() {
        let front = Rect::new(-1920, 0, 1500, 1040);
        assert_eq!(place((-1000, 500), front, &[], &[(-900, 520)]), Some((-408, 500)));
        let left = Rect::new(-1500, 0, 1500, 1040);
        assert_eq!(place((-1000, 500), left, &[], &[(-900, 520)]), Some((-1632, 500)));
        // Close to the mouse at that height, but not at the top.
        assert_eq!(place((-600, 500), front, &[], &[(-450, 520)]), Some((-408, 12)));
    }

    #[test]
    fn it_takes_only_the_ways_that_are_wanted() {
        let front = Rect::new(-1920, 0, 1500, 1040);
        let go = |ways| quiet_place(Rect::new(-1000, 500, 120, 44), DESK, front, &[], &[(-900, 520)], ways).map(|r| (r.x, r.y));
        assert_eq!(go(Ways { side: true, corner: false, ..ALL }), Some((-408, 500)));
        assert!(go(Ways { side: false, corner: true, ..ALL }).is_some_and(|(x, y)| [-1908, -132].contains(&x) && [12, 984].contains(&y)));
        assert_eq!(go(Ways { side: false, corner: false, ..ALL }), None);
    }

    #[test]
    fn it_goes_to_the_far_corner_if_there_is_no_desktop() {
        let busy = [(-1800, 100)];
        for (front, others) in [
            (DESK, vec![]),
            (Rect::new(-1920, 0, 960, 1040), vec![Rect::new(-960, 0, 960, 1040)]),
            (Rect::new(-1920, 0, 1800, 1040), vec![]),
        ] {
            assert_eq!(place((-1700, 90), front, &others, &busy), Some((-132, 984)), "{front:?}");
        }
        let everywhere = [(-1900, 20), (-20, 20), (-1900, 1000), (-20, 1000)];
        assert_eq!(place((-1000, 500), DESK, &[], &everywhere), None);
        let tiny = Rect::new(0, 0, 100, 40);
        assert_eq!(quiet_place(Rect::new(0, 0, 120, 44), tiny, tiny, &[], &[], Ways { far: 10, ..ALL }), None);
    }
}
