//! Where a small pill belongs: near an app, or as a part of TickLet that grows out of it. In physical pixels.

use crate::geometry::Rect;
use serde::{Deserialize, Serialize};

/// Where near an app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Place {
    #[default]
    TopMiddle,
    TopLeft,
    TopRight,
    BottomMiddle,
    BottomLeft,
    BottomRight,
}

impl Place {
    pub const ALL: [Place; 6] =
        [Place::TopMiddle, Place::TopLeft, Place::TopRight, Place::BottomMiddle, Place::BottomLeft, Place::BottomRight];

    pub fn name(self) -> &'static str {
        match self {
            Place::TopMiddle => "Top, middle",
            Place::TopLeft => "Top, left",
            Place::TopRight => "Top, right",
            Place::BottomMiddle => "Bottom, middle",
            Place::BottomLeft => "Bottom, left",
            Place::BottomRight => "Bottom, right",
        }
    }

    fn is_top(self) -> bool {
        matches!(self, Place::TopMiddle | Place::TopLeft | Place::TopRight)
    }
}

/// The app beside whose edges the pill lies, and what it must keep free.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Near {
    pub app: Rect,
    /// The part of the screen that may be used.
    pub area: Rect,
    /// Kept free at the top of the app, for its title bar.
    pub title: i32,
    pub margin: i32,
    /// TickLet, which must stay readable.
    pub ticklet: Option<Rect>,
}

impl Near {
    pub fn spot(&self, place: Place, (w, h): (i32, i32)) -> (i32, i32) {
        let (app, side) = (self.app, self.margin * 2);
        let x = match place {
            Place::TopMiddle | Place::BottomMiddle => app.x + (app.w - w) / 2,
            Place::TopLeft | Place::BottomLeft => app.x + side,
            Place::TopRight | Place::BottomRight => app.x + app.w - w - side,
        };
        // A low window has no room below its title bar.
        let title = if app.h < h + 2 * self.title { self.margin } else { self.title };
        let y = if place.is_top() { app.y + title } else { app.y + app.h - h - side };
        self.free(self.inside((x, y), (w, h)), (w, h), place.is_top())
    }

    /// Where the user has put it: from the middle of the app's upper edge to the middle of the pill's.
    pub fn moved_spot(&self, (dx, dy): (i32, i32), (w, h): (i32, i32)) -> (i32, i32) {
        self.inside((self.app.x + self.app.w / 2 + dx - w / 2, self.app.y + dy), (w, h))
    }

    /// The opposite of `moved_spot`.
    pub fn moved_by(&self, (x, y): (i32, i32), w: i32) -> (i32, i32) {
        (x + w / 2 - self.app.x - self.app.w / 2, y - self.app.y)
    }

    fn inside(&self, (x, y): (i32, i32), (w, h): (i32, i32)) -> (i32, i32) {
        let a = self.area;
        let fit = |v: i32, size: i32, start: i32, len: i32| v.min(start + len - size).max(start);
        (fit(x, w, a.x, a.w), fit(y, h, a.y + self.margin, a.h - 2 * self.margin))
    }

    /// Below TickLet if it would lie over it, or above it near the lower edge.
    fn free(&self, (x, y): (i32, i32), (w, h): (i32, i32), down: bool) -> (i32, i32) {
        let Some(t) = self.ticklet else { return (x, y) };
        let m = self.margin;
        let is_free = |y: i32| x >= t.x + t.w + m || x + w + m <= t.x || y >= t.y + t.h + m || y + h + m <= t.y;
        let (below, above) = (t.y + t.h + m, t.y - m - h);
        let tries = if down { [y, below, above] } else { [y, above, below] };
        (x, tries.into_iter().find(|y| is_free(*y) && self.inside((x, *y), (w, h)).1 == *y).unwrap_or(y))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Right,
    Left,
}

/// Which of these lengths can grow out of `shape`, and on which side, if only `room` (left and right end) is free.
/// The longer texts come first, and each is tried to the right before the left.
pub fn growth(shape: Rect, room: (i32, i32), lengths: &[i32]) -> Option<(usize, Side)> {
    let (left, right) = (shape.x - room.0, room.1 - shape.x - shape.w);
    lengths.iter().enumerate().find_map(|(i, n)| match () {
        _ if *n <= right => Some((i, Side::Right)),
        _ if *n <= left => Some((i, Side::Left)),
        _ => None,
    })
}

/// How TickLet says something without ever moving.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// It grows to this side.
    Grown(Side),
    /// The text takes the place of the time for a moment.
    Inside,
    /// A flap right below or above it, which needs no room in its bar.
    Flap,
}

/// The first form that fits, and which of its texts. `grown` is how far each text makes TickLet grow, `inside` how wide
/// each is in the place of the time; the longer ones come first. The flap has room for the longest.
pub fn form(shape: Rect, free: Option<(i32, i32)>, grown: &[i32], inside: &[i32]) -> (Form, usize) {
    if let Some((i, side)) = free.and_then(|room| growth(shape, room, grown)) {
        return (Form::Grown(side), i);
    }
    let fits = inside.iter().position(|w| *w <= shape.w);
    fits.map_or((Form::Flap, 0), |i| (Form::Inside, i))
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect::new(0, 0, 1920, 1032);
    const PILL: (i32, i32) = (200, 32);

    fn near(app: Rect) -> Near {
        Near { app, area: AREA, title: 52, margin: 8, ticklet: None }
    }

    #[test]
    fn six_places_near_an_app() {
        let n = near(Rect::new(100, 200, 800, 600));
        let at = Place::ALL.map(|p| n.spot(p, PILL));
        assert_eq!(at, [(400, 252), (116, 252), (684, 252), (400, 752), (116, 752), (684, 752)]);
        assert_eq!(near(AREA).spot(Place::TopMiddle, PILL), (860, 52));
        assert_eq!(near(Rect::new(100, 200, 800, 120)).spot(Place::TopMiddle, PILL), (400, 208), "a low window");
        let names: std::collections::BTreeSet<_> = Place::ALL.map(Place::name).into();
        assert_eq!(names.len(), 6);
    }

    #[test]
    fn it_can_be_read_wherever_the_app_is() {
        for app in [Rect::new(-700, -300, 800, 600), Rect::new(1700, 1000, 800, 600), Rect::new(5000, 5000, 1, 1)] {
            for p in Place::ALL {
                let (x, y) = near(app).spot(p, PILL);
                assert!(x >= 0 && x + PILL.0 <= AREA.w && y >= 8 && y + PILL.1 <= AREA.h - 8, "{p:?} {app:?}");
            }
        }
    }

    #[test]
    fn it_never_lies_over_ticklet() {
        let app = Rect::new(100, 200, 800, 600);
        let on = |t: Rect, p| Near { ticklet: Some(t), ..near(app) }.spot(p, PILL);
        assert_eq!(on(Rect::new(450, 240, 120, 44), Place::TopMiddle), (400, 292));
        assert_eq!(on(Rect::new(450, 740, 120, 44), Place::BottomMiddle), (400, 700));
        assert_eq!(on(Rect::new(1500, 252, 120, 44), Place::TopMiddle), (400, 252), "elsewhere");
        // No room below at the end of the screen.
        let low = Near { area: Rect::new(0, 0, 1920, 330), ..near(app) };
        assert_eq!(Near { ticklet: Some(Rect::new(450, 250, 120, 44)), ..low }.spot(Place::TopMiddle, PILL), (400, 210));
    }

    #[test]
    fn a_place_of_the_users_own_moves_with_the_app() {
        let n = near(Rect::new(100, 200, 800, 600));
        let by = n.moved_by((300, 500), 200);
        assert_eq!(n.moved_spot(by, PILL), (300, 500));
        assert_eq!(near(Rect::new(200, 210, 800, 600)).moved_spot(by, PILL), (400, 510));
        assert_eq!(n.moved_spot(by, (100, 32)), (350, 500), "a shorter text keeps its middle");
        assert_eq!(near(Rect::new(1800, 900, 800, 600)).moved_spot(by, PILL), (1720, 992), "never beyond the screen");
    }

    #[test]
    fn there_is_always_a_way_to_say_it() {
        let t = Rect::new(500, 10, 100, 44);
        assert_eq!(form(t, Some((0, 1920)), &[150, 90], &[110, 80]), (Form::Grown(Side::Right), 0));
        assert_eq!(form(t, Some((490, 610)), &[150, 90], &[110, 80]), (Form::Inside, 1));
        assert_eq!(form(t, None, &[150, 90], &[100]), (Form::Inside, 0));
        assert_eq!(form(t, Some((490, 610)), &[150, 90], &[110, 101]), (Form::Flap, 0));
        assert_eq!(form(t, None, &[], &[]), (Form::Flap, 0));
    }

    #[test]
    fn growing_to_the_side_with_room() {
        let t = Rect::new(500, 10, 100, 44);
        assert_eq!(growth(t, (0, 1920), &[150, 90]), Some((0, Side::Right)));
        assert_eq!(growth(t, (0, 700), &[150, 90]), Some((0, Side::Left)));
        assert_eq!(growth(t, (400, 700), &[150, 90]), Some((1, Side::Right)));
        assert_eq!(growth(t, (400, 610), &[150, 90]), Some((1, Side::Left)));
        assert_eq!(growth(t, (450, 640), &[150, 90]), None);
        assert_eq!(growth(t, (0, 1920), &[]), None);
    }
}
