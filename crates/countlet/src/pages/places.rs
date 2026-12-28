//! Where the widget sits and how it stays out of the way.

use super::Page;
use crate::{
    parts::{saved::Saved, views::Views},
    signal::Me,
    widget::{away::Away, snap::Snap},
    Live,
};
use countlet_core::settings::{WhenFloating, WhenFull};
use std::rc::Rc;

pub struct PlacesPage {
    me: Me<PlacesPage>,
    saved: Rc<Saved>,
    snap: Rc<Snap>,
    away: Rc<Away>,
}

impl PlacesPage {
    pub fn new(saved: Rc<Saved>, snap: Rc<Snap>, away: Rc<Away>) -> Rc<Self> {
        Rc::new_cyclic(|me| PlacesPage { me: Me::new(me), saved, snap, away })
    }
}

impl Page for PlacesPage {
    fn connect(&self, l: &Live<'_>) {
        l.on_set_remember_places(self.me.link(|p, on| p.snap.set_remember_places(on)));
        l.on_set_snap_title(self.me.link(|p, on| p.snap.set_title_bar(on)));
        l.on_set_follow(self.me.link(|p, on| p.snap.set_follow(on)));
        l.on_set_snap_taskbar(self.me.link(|p, on| p.snap.set_taskbar(on)));
        l.on_set_move_away(self.me.link(|p, on| p.away.turn(on)));
        l.on_set_when_floating(self.me.link(|p, i| {
            p.away.set_when_floating(if i == 1 { WhenFloating::FadeAndMove } else { WhenFloating::Fade });
        }));
        let f = self.me.link(|p, (i, on)| p.away.set_way(i, on));
        l.on_set_way_aside(move |i, on| f((i, on)));
        l.on_set_when_full(self.me.link(|p, i| {
            p.away.set_when_full(match i {
                1 => WhenFull::Notify,
                2 => WhenFull::Normal,
                _ => WhenFull::Faint,
            });
        }));
    }

    fn fill(&self, views: &Views) {
        let s = self.saved.settings().borrow();
        views.each(|l| {
            l.set_finding(super::notes::place_of(s.snap.finding));
            l.set_remember_places(s.snap.remember_places);
            l.set_snap_title(s.snap.title_bar);
            l.set_follow(s.snap.follow);
            l.set_snap_taskbar(s.snap.taskbar);
            l.set_move_away(s.away.on);
            l.set_when_floating(s.away.floating as i32);
            l.set_aside_title(s.away.to_title_bar);
            l.set_aside_side(s.away.to_side);
            l.set_aside_corner(s.away.to_corner);
            l.set_when_full(s.away.full as i32);
        });
    }
}
