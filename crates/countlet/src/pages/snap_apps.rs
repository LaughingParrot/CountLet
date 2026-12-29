//! The table of all apps with the way in which TickLet finds its place in each: one app, some of them or all.

use super::{icons::Icons, notes::NotesPage, rings::first_letter, Page, Place};
use crate::{
    lists::{at, put_all},
    parts::{saved::Saved, views::Views},
    signal::Me,
    tracking::Tracking,
    usage::{store::KnownApp, Ask},
    widget::{placing::Placing, snap::Snap},
    win::program::{DESKTOP, OURS},
    Live, SnapRow,
};
use countlet_core::{
    finding::Level,
    settings::{file_of, Choice, Settings},
};
use slint::{ModelRc, VecModel};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    rc::Rc,
};

/// The colours that letters can have.
const INKS: u32 = 5;

/// An app in the table, by its key.
struct Line {
    key: String,
    name: String,
    choice: Choice,
    place: &'static str,
}

pub struct SnapAppsPage {
    me: Me<SnapAppsPage>,
    saved: Rc<Saved>,
    snap: Rc<Snap>,
    placing: Rc<Placing>,
    tracking: Rc<Tracking>,
    notes: Rc<NotesPage>,
    icons: Rc<Icons>,
    open: Cell<bool>,
    /// The group that is shown: all, or the apps with this choice.
    group: Cell<Option<Choice>>,
    picked: RefCell<BTreeSet<String>>,
    /// Those that were changed while the table is open stay in it, also if nothing is left to remember.
    touched: RefCell<BTreeSet<String>>,
    rows: Rc<VecModel<SnapRow>>,
    /// The app of each row.
    keys: RefCell<Vec<String>>,
}

/// Every app with something of its own, by its key, and `more`. Of a full screen only the file name is known.
fn known(s: &Settings, more: &BTreeSet<String>) -> BTreeSet<String> {
    let mut keys: BTreeSet<String> = s.snap.known().into_iter().map(str::to_owned).collect();
    keys.extend(more.iter().cloned());
    for app in s.away.spots.keys() {
        if !keys.iter().any(|k| file_of(k) == app) {
            keys.insert(app.clone());
        }
    }
    keys
}

fn place_of(s: &Settings, key: &str) -> &'static str {
    match (s.snap.choice(key), s.snap.spot(key)) {
        (Choice::Off, _) => "Floats",
        (_, Some(_)) => "Your place",
        (Choice::Way(Level::Hand), None) => "Drag it there",
        _ if s.away.spots.contains_key(file_of(key)) => "In full screen",
        _ => "",
    }
}

fn number_of(c: Choice) -> i32 {
    Choice::ALL.iter().position(|x| *x == c).map_or(0, |i| i as i32)
}

/// Always the same one for an app.
fn ink(name: &str) -> i32 {
    (name.bytes().fold(0_u32, |sum, b| sum.wrapping_mul(31).wrapping_add(b.into())) % INKS) as i32
}

impl SnapAppsPage {
    pub fn new(saved: Rc<Saved>, snap: Rc<Snap>, placing: Rc<Placing>, tracking: Rc<Tracking>, notes: Rc<NotesPage>, icons: Rc<Icons>) -> Rc<Self> {
        Rc::new_cyclic(|me| SnapAppsPage {
            me: Me::new(me),
            saved,
            snap,
            placing,
            tracking,
            notes,
            icons,
            open: Cell::default(),
            group: Cell::default(),
            picked: RefCell::default(),
            touched: RefCell::default(),
            rows: Rc::default(),
            keys: RefCell::default(),
        })
    }

    /// By name: every app with something of its own, those that were used while tracking was on, and those that are open.
    fn lines(&self) -> Vec<Line> {
        let s = self.saved.settings().borrow();
        for list in [&self.touched, &self.picked] {
            let now = list.borrow().iter().map(|k| s.snap.listed_as(k)).collect();
            list.replace(now);
        }
        let mut keys = known(&s, &self.touched.borrow());
        let used: Vec<String> = self.tracking.known.apps.borrow().iter().map(|r| r.app.exe.to_lowercase()).filter(|e| ![DESKTOP, OURS].contains(&e.as_str())).collect();
        for exe in used {
            if !keys.iter().any(|k| file_of(k) == exe) {
                keys.insert(exe);
            }
        }
        let line = |key: String| Line { name: self.tracking.title_of(&key), choice: s.snap.choice(&key), place: place_of(&s, &key), key };
        let mut all: Vec<Line> = keys.into_iter().map(line).collect();
        all.sort_by_cached_key(|l| (l.name.to_lowercase(), l.key.clone()));
        // Two programs with the same name are told apart by a number.
        for i in 1..all.len() {
            let same = all[..i].iter().rev().take_while(|l| file_of(&l.key) == file_of(&all[i].key)).count();
            if same > 0 {
                all[i].name = format!("{} ({})", all[i].name, same + 1);
            }
        }
        all
    }

    fn row(&self, l: &Line, with_icon: bool) -> SnapRow {
        SnapRow {
            name: l.name.as_str().into(),
            place: l.place.into(),
            choice: number_of(l.choice),
            picked: self.picked.borrow().contains(&l.key),
            icon: with_icon.then(|| self.icons.of(file_of(&l.key))).flatten().unwrap_or_default(),
            letter: first_letter(&l.name),
            colour: ink(file_of(&l.key)),
        }
    }

    fn show(&self, on: bool) {
        self.open.set(on);
        self.group.set(None);
        self.picked.take();
        self.touched.take();
        if on {
            self.tracking.ask(Ask::Apps);
        }
        self.saved.changed();
    }

    fn key(&self, i: i32) -> Option<String> {
        self.keys.borrow().get(usize::try_from(i).ok()?).cloned()
    }

    fn picked(&self) -> Vec<String> {
        self.picked.borrow().iter().cloned().collect()
    }

    /// Looking at a picture needs the consent of the user, once.
    fn choose(&self, apps: Vec<String>, choice: Option<Choice>) {
        let Some(choice) = choice.filter(|_| !apps.is_empty()) else { return };
        if choice == Choice::Way(Level::Picture) && !self.snap.pictures_allowed() {
            let agreed = self.me.link(|p, apps: Vec<String>| {
                p.snap.agree_to_pictures();
                p.change(&apps, Choice::Way(Level::Picture));
            });
            self.notes.ask_for_pictures(move || agreed(apps.clone()));
            // The list shows again what counts.
            return self.saved.changed();
        }
        self.change(&apps, choice);
    }

    fn change(&self, apps: &[String], choice: Choice) {
        self.touched.borrow_mut().extend(apps.iter().cloned());
        self.snap.choose(apps, choice);
        if choice == Choice::Way(Level::Hand) {
            self.placing.want(apps);
        } else {
            self.placing.forget(apps);
        }
    }

    fn forget(&self, apps: &[String]) {
        self.touched.borrow_mut().retain(|k| !apps.contains(k));
        self.picked.borrow_mut().retain(|k| !apps.contains(k));
        self.snap.forget(Some(apps));
    }

    fn pick(&self, key: String) {
        let mut picked = self.picked.borrow_mut();
        if !picked.remove(&key) {
            picked.insert(key);
        }
        drop(picked);
        self.saved.changed();
    }
}

impl Page for SnapAppsPage {
    fn connect(&self, l: &Live<'_>) {
        l.set_snap_apps(self.rows.clone().into());
        l.on_open_snap_apps(self.me.link(SnapAppsPage::show));
        l.on_show_snap_group(self.me.link(|p, i: i32| {
            p.group.set(at(&Choice::ALL, i - 1));
            p.picked.take();
            p.saved.changed();
        }));
        let choose = self.me.link(|p, (i, c)| p.choose(p.key(i).into_iter().collect(), at(&Choice::ALL, c)));
        l.on_choose_snap_app(move |i, c| choose((i, c)));
        l.on_choose_snap_apps(self.me.link(|p, c| p.choose(p.picked(), at(&Choice::ALL, c))));
        l.on_pick_snap_app(self.me.link(|p, i| {
            if let Some(k) = p.key(i) {
                p.pick(k);
            }
        }));
        l.on_pick_snap_apps(self.me.link(|p, on| {
            p.picked.replace(if on { p.keys.borrow().iter().cloned().collect() } else { BTreeSet::new() });
            p.saved.changed();
        }));
        l.on_forget_snap_app(self.me.link(|p, i| p.forget(p.key(i).as_slice())));
        l.on_forget_picked_snap_apps(self.me.call(|p| p.forget(&p.picked())));
        l.on_forget_snap_apps(self.me.call(|p| {
            p.touched.take();
            p.picked.take();
            p.snap.forget(None);
        }));
    }

    fn fill(&self, views: &Views) {
        let known = known(&self.saved.settings().borrow(), &BTreeSet::new()).len() as i32;
        views.each(|l| l.set_snap_known(known));
        if !self.open.get() {
            return;
        }
        let all = self.lines();
        let mut groups = vec![all.len() as i32];
        groups.extend(Choice::ALL.map(|c| all.iter().filter(|l| l.choice == c).count() as i32));
        let shown: Vec<&Line> = all.iter().filter(|l| self.group.get().is_none_or(|g| l.choice == g)).collect();
        self.keys.replace(shown.iter().map(|l| l.key.clone()).collect());
        let with_icons = self.tracking.shows_icons();
        if with_icons {
            let apps: Vec<KnownApp> = shown.iter().map(|l| KnownApp { exe: file_of(&l.key).into(), name: l.name.clone() }).collect();
            self.icons.want(apps.iter());
        }
        put_all(&self.rows, shown.iter().map(|l| self.row(l, with_icons)).collect());
        // One that has left the group can still be picked, so that it can be changed again at once.
        let (group, picked) = (self.group.get().map_or(0, |g| 1 + number_of(g)), self.picked.borrow().len() as i32);
        let groups = ModelRc::new(VecModel::from(groups));
        views.each(|l| {
            l.set_snap_group(group);
            l.set_snap_groups(groups.clone());
            l.set_snap_picked(picked);
        });
    }

    fn leave(&self, place: Place) {
        if place == Place::Settings {
            self.open.set(false);
            self.picked.take();
            self.touched.take();
        }
    }
}
