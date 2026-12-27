//! Where things go on the screens. Everything is in physical pixels.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// The edge that stays still when the widget changes width.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Anchor {
    Right,
    #[default]
    Left,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Rect { x, y, w, h }
    }

    /// The top corner that stays still when the width changes.
    pub fn fixed_edge(self, a: Anchor) -> (i32, i32) {
        (if a == Anchor::Left { self.x } else { self.x + self.w }, self.y)
    }

    /// The opposite of `fixed_edge`, for any size.
    pub fn from_edge((x, y): (i32, i32), (w, h): (i32, i32), a: Anchor) -> Self {
        Rect::new(if a == Anchor::Left { x } else { x - w }, y, w, h)
    }

    pub fn contains(self, (x, y): (i32, i32), margin: i32) -> bool {
        (self.x - margin..self.x + self.w + margin).contains(&x)
            && (self.y - margin..self.y + self.h + margin).contains(&y)
    }

    /// Moves this inside `area`. If it is too big, its top left corner stays visible.
    pub fn inside(self, area: Rect) -> Rect {
        let fit = |v: i32, size: i32, start: i32, len: i32| v.min(start + len - size).max(start);
        Rect { x: fit(self.x, self.w, area.x, area.w), y: fit(self.y, self.h, area.y, area.h), ..self }
    }

    /// Squared distance from this one's centre; zero when the centre is inside `area`.
    fn distance(self, area: Rect) -> i64 {
        let gap = |c: i32, start: i32, len: i32| i64::from((start - c).max(c - (start + len - 1)).max(0));
        let (dx, dy) = (gap(self.x + self.w / 2, area.x, area.w), gap(self.y + self.h / 2, area.y, area.h));
        dx * dx + dy * dy
    }
}

/// Whether two things cover each other, even by one pixel.
pub fn overlap(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

/// The nearest place for the widget where it is `gap` away from `other`, on any side of it. Nothing if no area has room.
pub fn place_beside(widget: Rect, other: Rect, areas: &[Rect], gap: i32) -> Option<Rect> {
    let sides = areas.iter().flat_map(|a| {
        let (right, bottom) = (a.x + a.w, a.y + a.h);
        let (from_x, to_x) = ((other.x + other.w + gap).max(a.x), (other.x - gap).min(right));
        let (from_y, to_y) = ((other.y + other.h + gap).max(a.y), (other.y - gap).min(bottom));
        [
            Rect::new(from_x, a.y, right - from_x, a.h),
            Rect::new(a.x, a.y, to_x - a.x, a.h),
            Rect::new(a.x, from_y, a.w, bottom - from_y),
            Rect::new(a.x, a.y, a.w, to_y - a.y),
        ]
    });
    let far = |r: &Rect| i64::from(r.x - widget.x).pow(2) + i64::from(r.y - widget.y).pow(2);
    sides.filter(|s| s.w >= widget.w && s.h >= widget.h).map(|s| widget.inside(s)).min_by_key(far)
}

/// Whether a point is on the widget: a pill, or a disc when it is as wide as high. The corners around it do not count.
pub fn is_on(shape: Rect, (x, y): (i32, i32)) -> bool {
    // In halves of a pixel, so that the middle of an even size is exact.
    let (x, y) = (2 * (x - shape.x) + 1, 2 * (y - shape.y) + 1);
    // The nearest point of the line between the middles of both round ends.
    let middle = x.clamp(shape.h.min(shape.w), (2 * shape.w - shape.h).max(shape.w));
    let (dx, dy) = (x - middle, y - shape.h);
    dx * dx + dy * dy <= shape.h * shape.h
}

/// The area that holds the widget's centre, or the closest one.
pub fn nearest(widget: Rect, areas: &[Rect]) -> Option<Rect> {
    areas.iter().copied().min_by_key(|a| widget.distance(*a))
}

/// Fully inside one screen: the one holding its centre, or the closest.
pub fn keep_visible(widget: Rect, work_areas: &[Rect]) -> Rect {
    nearest(widget, work_areas).map_or(widget, |a| widget.inside(a))
}

pub fn first_position(size: (i32, i32), primary: Rect, margin: i32) -> Rect {
    Rect::new(primary.x + primary.w - size.0 - margin, primary.y + margin, size.0, size.1)
}

pub fn anchor_for(widget: Rect, area: Rect) -> Anchor {
    if widget.x - area.x <= 8 {
        Anchor::Left
    } else {
        Anchor::Right
    }
}

pub fn resize(widget: Rect, size: (i32, i32), a: Anchor) -> Rect {
    Rect::from_edge(widget.fixed_edge(a), size, a)
}

/// The fixed edge stays put unless the new size would then reach past the screen.
/// The widget never changes to another screen by growing.
pub fn fit(widget: Rect, size: (i32, i32), a: Anchor, work_areas: &[Rect]) -> Rect {
    let grown = resize(widget, size, a);
    nearest(widget, work_areas).map_or(grown, |home| grown.inside(home))
}

/// Below the widget, or above it when there is no room.
pub fn message_spot(widget: Rect, msg: (i32, i32), area: Rect, gap: i32) -> Rect {
    let below = widget.y + widget.h + gap;
    let y = if below + msg.1 <= area.y + area.h { below } else { widget.y - gap - msg.1 };
    Rect::new(widget.x + (widget.w - msg.0) / 2, y, msg.0, msg.1).inside(area)
}

/// The panel around the widget, which lies in its upper right corner. Near the lower end of the screen it opens
/// upwards, and the widget lies in its lower right corner. Whether that is so comes second.
pub fn around_spot(widget: Rect, (w, h): (i32, i32), area: Rect, margin: i32) -> (Rect, bool) {
    let x = widget.x + widget.w + margin - w;
    let down = widget.y - margin;
    let up = widget.y + widget.h + margin - h;
    let upwards = down + h > area.y + area.h && up >= area.y;
    (Rect::new(x, if upwards { up } else { down }, w, h).inside(area), upwards)
}

/// A list below the panel around the widget, or above it, with the same right edge.
pub fn beside_spot(panel: Rect, (w, h): (i32, i32), area: Rect, gap: i32, upwards: bool) -> Rect {
    let (above, below) = (panel.y - gap - h, panel.y + panel.h + gap);
    let fits = |y: i32| y >= area.y && y + h <= area.y + area.h;
    let y = if upwards && fits(above) || !fits(below) { above } else { below };
    Rect::new(panel.x + panel.w - w, y, w, h).inside(area)
}

/// The corner beside the tray.
pub fn panel_spot(size: (i32, i32), area: Rect, margin: i32) -> Rect {
    Rect::new(area.x + area.w - size.0 - margin, area.y + area.h - size.1 - margin, size.0, size.1).inside(area)
}

/// A menu with its lower right corner at the mouse, or as close to it as the screen allows.
pub fn menu_spot((w, h): (i32, i32), (x, y): (i32, i32), area: Rect) -> (i32, i32) {
    let r = Rect::new(x - w, y - h, w, h).inside(area);
    (r.x, r.y)
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Rect = Rect::new(0, 0, 1920, 1032);
    const B: Rect = Rect::new(1920, 0, 2560, 1392);

    fn w(x: i32, y: i32) -> Rect {
        Rect::new(x, y, 120, 44)
    }

    #[test]
    fn beside_another_window() {
        let window = Rect::new(530, 171, 860, 690);
        let at = |x, y| place_beside(w(x, y), window, &[A], 12).unwrap();
        assert_eq!(at(1200, 400), Rect::new(1402, 400, 120, 44));
        assert_eq!(at(560, 400), Rect::new(398, 400, 120, 44));
        assert_eq!(at(900, 180), Rect::new(900, 115, 120, 44));
        assert_eq!(at(900, 850), Rect::new(900, 873, 120, 44));
        // Too near counts too, and what is far away stays.
        assert_eq!((at(1395, 400).x, at(1700, 20)), (1402, w(1700, 20)));
        assert_eq!(place_beside(w(9, 9), A, &[A], 12), None);
        assert_eq!(place_beside(w(1000, 500), A, &[A, B], 12), Some(Rect::new(1932, 500, 120, 44)));
        assert!(overlap(w(0, 0), w(119, 43)) && !overlap(w(0, 0), w(120, 0)) && !overlap(w(0, 0), w(0, 44)));
    }

    #[test]
    fn the_panel_stays_on_the_screen() {
        let left = Rect::new(-1920, 0, 1920, 1080);
        let (size, inner) = ((190, 160), |a: Rect, r: Rect| r.x >= a.x && r.y >= a.y && r.x + r.w <= a.x + a.w && r.y + r.h <= a.y + a.h);
        for a in [A, B, left] {
            for (x, y) in [(a.x, a.y), (a.x + a.w - 120, a.y), (a.x, a.y + a.h - 44), (a.x + a.w - 120, a.y + a.h - 44)] {
                let (r, upwards) = around_spot(w(x, y), size, a, 5);
                assert!(inner(a, r), "{r:?} in {a:?}");
                assert_eq!(upwards, y > a.y);
            }
        }
        assert_eq!(around_spot(w(800, 500), size, A, 5), (Rect::new(735, 495, 190, 160), false), "in its upper right corner");
        assert_eq!(around_spot(w(800, 980), size, A, 5), (Rect::new(735, 869, 190, 160), true), "in its lower right corner");
    }

    #[test]
    fn a_list_beside_the_panel() {
        let panel = Rect::new(735, 495, 190, 160);
        assert_eq!(beside_spot(panel, (460, 40), A, 4, false), Rect::new(465, 659, 460, 40));
        assert_eq!(beside_spot(panel, (460, 40), A, 4, true), Rect::new(465, 451, 460, 40));
        assert_eq!(beside_spot(Rect { y: 850, ..panel }, (460, 40), A, 4, false).y, 806, "no room below");
    }

    #[test]
    fn stays_inside() {
        assert_eq!(keep_visible(w(1900, 1020), &[A]), w(1800, 988));
        assert_eq!(keep_visible(w(-30, -9), &[A]), w(0, 0));
        assert_eq!(keep_visible(w(700, 300), &[A]), w(700, 300));
    }

    #[test]
    fn one_screen_only() {
        assert_eq!(keep_visible(w(1880, 100), &[A, B]), w(1920, 100));
        assert_eq!(keep_visible(w(1840, 100), &[A, B]), w(1800, 100));
    }

    #[test]
    fn lost_monitor() {
        assert_eq!(keep_visible(w(3000, 1300), &[A]), w(1800, 988));
        assert_eq!(keep_visible(w(3000, 1300), &[]), w(3000, 1300));
    }

    #[test]
    fn negative_monitor() {
        assert_eq!(keep_visible(w(50, 50), &[Rect::new(-1280, 0, 1280, 984)]), w(-120, 50));
    }

    #[test]
    fn first_spot_is_top_right() {
        assert_eq!(first_position((120, 44), B, 24), Rect::new(4336, 24, 120, 44));
    }

    #[test]
    fn anchors() {
        assert_eq!(anchor_for(w(5, 50), A), Anchor::Left);
        assert_eq!(anchor_for(w(500, 50), A), Anchor::Right);
        assert_eq!(resize(w(500, 50), (90, 44), Anchor::Right), Rect::new(530, 50, 90, 44));
        assert_eq!(resize(w(5, 50), (90, 44), Anchor::Left), Rect::new(5, 50, 90, 44));
    }

    #[test]
    fn a_new_size_stays_on_screen() {
        // A disc near the left edge becomes a pill.
        assert_eq!(fit(Rect::new(20, 50, 55, 55), (153, 55), Anchor::Right, &[A, B]), Rect::new(0, 50, 153, 55));
        assert_eq!(fit(w(500, 50), (90, 44), Anchor::Right, &[A]), Rect::new(530, 50, 90, 44));
        assert_eq!(fit(w(5, 50), (150, 44), Anchor::Left, &[A]), Rect::new(5, 50, 150, 44));
    }

    #[test]
    fn a_saved_edge_gives_the_same_place_at_any_width() {
        let saved = w(1000, 50).fixed_edge(Anchor::Right);
        assert_eq!(saved, (1120, 50));
        assert_eq!(Rect::from_edge(saved, (120, 44), Anchor::Right), w(1000, 50));
        assert_eq!(Rect::from_edge(saved, (150, 55), Anchor::Right), Rect::new(970, 50, 150, 55));
        assert_eq!(w(5, 50).fixed_edge(Anchor::Left), (5, 50));
        assert_eq!(Rect::from_edge((5, 50), (150, 55), Anchor::Left), Rect::new(5, 50, 150, 55));
    }

    #[test]
    fn message_side() {
        assert_eq!(message_spot(w(500, 50), (140, 30), A, 6), Rect::new(490, 100, 140, 30));
        assert_eq!(message_spot(w(500, 988), (140, 30), A, 6), Rect::new(490, 952, 140, 30));
        assert_eq!(message_spot(w(0, 50), (140, 30), A, 6), Rect::new(0, 100, 140, 30));
    }

    #[test]
    fn contains_includes_the_margin() {
        assert!(w(100, 100).contains((97, 146), 3));
        assert!(!w(100, 100).contains((96, 120), 3));
        assert!(!w(100, 100).contains((223, 120), 3));
    }

    #[test]
    fn panel() {
        assert_eq!(panel_spot((384, 476), A, 12), Rect::new(1524, 544, 384, 476));
        let menu = |at| menu_spot((432, 440), at, A);
        assert_eq!(menu((1700, 1000)), (1268, 560));
        assert_eq!(menu((1700, 1060)), (1268, 592), "above the taskbar");
        assert_eq!((menu((100, 50)), menu((5000, 5000))), ((0, 0), (1488, 592)));
    }
}
