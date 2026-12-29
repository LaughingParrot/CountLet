//! The way of the widget past the things in a bar. It is never seen over a search box or a button: where one is in the way,
//! it goes out of sight beside it, and comes into sight again where the bar is free.

use countlet_core::geometry::Rect;

/// Samples are this far apart, and there are never more than so many.
const STEP: i32 = 4;
const MOST: i32 = 600;

/// The bar of a window, on the screen. What is free in it counts from its left end.
pub struct Strip {
    pub at: Rect,
    pub free: Vec<(i32, i32)>,
}

impl Strip {
    fn touches(&self, r: Rect) -> bool {
        let at = self.at;
        r.x < at.x + at.w && r.x + r.w > at.x && r.y < at.y + at.h && r.y + r.h > at.y
    }

    /// The free part that this lies in.
    pub fn gap(&self, r: Rect) -> Option<(i32, i32)> {
        let (from, to) = (r.x - self.at.x, r.x + r.w - self.at.x);
        self.free.iter().copied().find(|(a, b)| *a <= from + 1 && to <= *b + 1)
    }
}

/// Where it is seen last on this side, and first on the other one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Detour {
    pub leave: (i32, i32),
    pub enter: (i32, i32),
}

/// `bars` has the one in front first. `same` says that it stays in the same bar: then something new may lie where it is
/// now, and it only has to get out from there. It is seen going no further than `drift`.
pub fn detour(from: Rect, to: Rect, bars: &[Strip], same: bool, drift: i32) -> Option<Detour> {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let far = dx.abs().max(dy.abs());
    let steps = (far / STEP).clamp(1, MOST);
    let at = |i: i32| Rect { x: from.x + dx * i / steps, y: from.y + dy * i / steps, ..to };
    let is_free = |i: i32| {
        let r = at(i);
        bars.iter().find(|b| b.touches(r)).is_none_or(|b| b.gap(r).is_some())
    };
    let first = if same { (0..=steps).find(|i| is_free(*i))? } else { 0 };
    let last = (first..=steps).rev().find(|i| is_free(*i)).unwrap_or(steps);
    if (first..last).all(is_free) {
        return None;
    }
    let most = (drift * steps / far.max(1)).min(steps / 2);
    let leave = (1..=most).take_while(|i| is_free(*i)).last().filter(|_| is_free(0)).unwrap_or(0);
    let enter = (1..=most).map(|i| steps - i).take_while(|i| is_free(*i)).last().filter(|_| is_free(steps)).unwrap_or(steps);
    let spot = |i| (at(i).x, at(i).y);
    Some(Detour { leave: spot(leave), enter: spot(enter) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: i32, y: i32) -> Rect {
        Rect::new(x, y, 60, 30)
    }

    fn bar() -> Strip {
        Strip { at: Rect::new(100, 0, 1000, 32), free: vec![(0, 300), (500, 900)] }
    }

    #[test]
    fn a_free_way_needs_no_detour() {
        assert_eq!(detour(at(620, 1), at(900, 1), &[bar()], true, 40), None);
        assert_eq!(detour(at(620, 400), at(620, 1), &[bar()], false, 40), None, "from below");
        assert_eq!(detour(at(0, 500), at(900, 500), &[bar()], false, 40), None, "not in the bar");
        assert_eq!(detour(at(620, 1), at(620, 1), &[bar()], true, 40), None);
    }

    #[test]
    fn past_a_search_box_it_is_seen_only_beside_it() {
        let bar = bar();
        let d = detour(at(300, 1), at(900, 1), &[bar], true, 40).unwrap();
        assert!((330..=340).contains(&d.leave.0) && (860..=870).contains(&d.enter.0), "{d:?}");
        let near = detour(at(338, 1), at(604, 1), &[self::bar()], true, 40).unwrap();
        assert!(near.leave.0 <= 341 && near.enter.0 >= 599, "{near:?}");
    }

    #[test]
    fn it_gets_out_from_under_something_new() {
        assert_eq!(detour(at(450, 1), at(620, 1), &[bar()], true, 40), None);
        let other = detour(at(450, 1), at(620, 1), &[bar()], false, 40).unwrap();
        assert_eq!(other.leave, (450, 1), "in another bar it goes out of sight at once");
    }
}
