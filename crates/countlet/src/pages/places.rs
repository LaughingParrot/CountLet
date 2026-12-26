//! Where the widget sits and how it stays out of the way.

use super::Page;
use crate::{
    lists::put_all,
    parts::{saved::Saved, views::Views},
    signal::Me,
    tracking::Tracking,
    widget::{away::Away, snap::Snap},
    Live, SnapRow,
};
use countlet_core::{
    finding::Level,
    settings::{file_of, SnapSettings, WhenFloating, WhenFull},
};
use slint::VecModel;
use std::{cell::RefCell, rc::Rc};

pub struct PlacesPage {
    me: Me<PlacesPage>,
    saved: Rc<Saved>,
    snap: Rc<Snap>,
    away: Rc<Away>,
    tracking: Rc<Tracking>,
    rows: Rc<VecModel<SnapRow>>,
    /// What each row is about.
    keys: RefCell<Vec<String>>,
}

/// What is known about one app, in a few words.
fn note(s: &SnapSettings, key: &str) -> String {
    if s.is_excepted(key) {
        return "TickLet doesn't snap here".into();
    }
    let way = match s.level(key) {
        Some(Level::Ask) => "Asks the window",
        Some(Level::Positions) => "Uses positions",
        Some(Level::Picture) => "Looks at a picture",
        Some(Level::Hand) if s.spot(key).is_none() => "Floats, until you drag it to a place",
        Some(Level::Hand) => "Placed by hand",
        None => "Your place",
    };
    let place = s.spot(key).is_some() && matches!(s.level(key), Some(l) if l != Level::Hand);
    format!("{way}{}", if place { ", your place" } else { "" })
}

impl PlacesPage {
    pub fn new(saved: Rc<Saved>, snap: Rc<Snap>, away: Rc<Away>, tracking: Rc<Tracking>) -> Rc<Self> {
        Rc::new_cyclic(|me| PlacesPage { me: Me::new(me), saved, snap, away, tracking, rows: Rc::default(), keys: RefCell::default() })
    }

    /// Two programs with the same name are told apart by a number.
    fn list(&self) -> Vec<SnapRow> {
        let s = self.saved.settings().borrow();
        let known = self.tracking.known.apps.borrow();
        let mut all: Vec<(String, String, String)> = Vec::new();
        for key in s.snap.known() {
            let file = file_of(key);
            let title = known.iter().find(|r| r.app.exe.eq_ignore_ascii_case(file)).map(|r| r.app.name.clone());
            let title = title.unwrap_or_else(|| file.trim_end_matches(".exe").to_owned());
            let same = all.iter().filter(|(_, t, _)| t.split(" (").next() == Some(&title)).count();
            let title = if same == 0 { title } else { format!("{title} ({})", same + 1) };
            all.push((key.to_owned(), title, note(&s.snap, key)));
        }
        self.keys.replace(all.iter().map(|(key, ..)| key.clone()).collect());
        all.into_iter().map(|(_, name, note)| SnapRow { name: name.into(), note: note.into() }).collect()
    }

    fn forget(&self, i: i32) {
        let key = usize::try_from(i).ok().and_then(|i| self.keys.borrow().get(i).cloned());
        if let Some(k) = key {
            self.snap.forget(Some(&k));
        }
    }
}

impl Page for PlacesPage {
    fn connect(&self, l: &Live<'_>) {
        l.set_snap_apps(self.rows.clone().into());
        l.on_forget_snap_app(self.me.link(PlacesPage::forget));
        l.on_forget_snap_apps(self.me.call(|p| p.snap.forget(None)));
        l.on_set_remember_places(self.me.link(|p, on| p.snap.set_remember_places(on)));
        l.on_set_snap_title(self.me.link(|p, on| p.snap.set_title_bar(on)));
        l.on_set_follow(self.me.link(|p, on| p.snap.set_follow(on)));
        l.on_set_snap_taskbar(self.me.link(|p, on| p.snap.set_taskbar(on)));
        l.on_set_move_away(self.me.link(|p, on| p.away.turn(on)));
        l.on_set_when_floating(self.me.link(|p, i| {
            p.away.set_when_floating(if i == 1 { WhenFloating::FadeAndMove } else { WhenFloating::Fade });
        }));
        l.on_set_when_full(self.me.link(|p, i| {
            p.away.set_when_full(match i {
                1 => WhenFull::Notify,
                2 => WhenFull::Normal,
                _ => WhenFull::Faint,
            });
        }));
    }

    fn fill(&self, views: &Views) {
        put_all(&self.rows, self.list());
        let s = self.saved.settings().borrow();
        views.each(|l| {
            l.set_finding(super::notes::place_of(s.snap.finding));
            l.set_remember_places(s.snap.remember_places);
            l.set_snap_title(s.snap.title_bar);
            l.set_follow(s.snap.follow);
            l.set_snap_taskbar(s.snap.taskbar);
            l.set_move_away(s.away.on);
            l.set_when_floating(s.away.floating as i32);
            l.set_when_full(s.away.full as i32);
        });
    }
}
