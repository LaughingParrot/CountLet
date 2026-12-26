//! Do not disturb: for a while, by itself, and for some apps and games.

use super::{pause_for, pause_until, paused_until, Page, Place};
use crate::{
    lists::put_all,
    parts::{saved::Saved, views::Views},
    signal::Me,
    tracking::Tracking,
    usage::Ask,
    win::{clock, games},
    Live, NamedRow,
};
use countlet_core::settings::{HealthSettings, Quiet};
use slint::VecModel;
use std::{cell::RefCell, rc::Rc};

/// What stands in the list, and what its cross changes.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Entry {
    /// A rule of the user, with its place among the lines.
    Rule(usize),
    /// A game that CountLet has recognised.
    Game(String),
}

pub struct QuietPage {
    me: Me<QuietPage>,
    saved: Rc<Saved>,
    tracking: Rc<Tracking>,
    entries: RefCell<Vec<Entry>>,
    rows: Rc<VecModel<NamedRow>>,
}

impl QuietPage {
    pub fn new(saved: Rc<Saved>, tracking: Rc<Tracking>) -> Rc<Self> {
        Rc::new_cyclic(|me| QuietPage {
            me: Me::new(me),
            saved,
            tracking,
            entries: RefCell::default(),
            rows: Rc::default(),
        })
    }

    /// The rules of the user, and then the games that were seen and are not among them.
    fn list(&self, h: &HealthSettings) -> Vec<(Entry, NamedRow)> {
        let known = self.tracking.known.apps.borrow();
        let row = |name: &str, note: &str| NamedRow { name: name.into(), note: note.into() };
        let rules = h.quiet_apps.entries().into_iter().map(|(line, rule)| {
            let app = known.iter().find(|r| r.app.exe.eq_ignore_ascii_case(rule));
            let shown = match app {
                Some(r) => row(&r.app.name, "Added by you"),
                None if rule.contains(['*', '/']) => row(rule, "Your rule"),
                None => row(rule.trim_end_matches(".exe"), "Added by you"),
            };
            (Entry::Rule(line), shown)
        });
        let new = |exe: &str| h.quiet_in_games && !h.not_games.contains(exe) && !h.quiet_apps.matches(exe);
        let games = games::seen().into_iter().filter(|(exe, _)| new(exe));
        rules.chain(games.map(|(exe, name)| (Entry::Game(exe), row(&name, "Recognized as a game")))).collect()
    }

    fn add(&self, i: i32) {
        let exe = {
            let apps = self.tracking.known.apps.borrow();
            usize::try_from(i).ok().and_then(|i| Some(apps.get(i)?.app.exe.to_lowercase()))
        };
        let Some(exe) = exe else { return };
        self.tracking.change_care(|h| {
            h.not_games.remove(&exe);
            h.quiet_apps.add(&exe);
        });
    }

    fn remove(&self, i: i32) {
        let entry = usize::try_from(i).ok().and_then(|i| self.entries.borrow().get(i).cloned());
        match entry {
            Some(Entry::Rule(line)) => self.tracking.change_care(|h| h.quiet_apps = h.quiet_apps.without(line)),
            Some(Entry::Game(exe)) => self.tracking.change_care(|h| {
                h.not_games.insert(exe);
            }),
            None => {}
        }
    }
}

impl Page for QuietPage {
    fn connect(&self, l: &Live<'_>) {
        l.set_quiet(self.rows.clone().into());
        l.on_pause_care(self.me.link(|p, how| p.tracking.change_care(|h| h.pause(pause_until(how)))));
        let f = self.me.link(|p, long| {
            if let Some(until) = pause_for(long) {
                p.tracking.change_care(|h| h.pause(Some(until)));
            }
        });
        l.on_pause_care_for(move |h, m| f((h, m)));
        l.on_turn_quiet(self.me.call(|p| {
            // On the whole computer, it ends and leaves what was before.
            p.tracking.change_care(|h| match h.quiet(clock::utc()) {
                Quiet::Everywhere => h.pause(None),
                was => h.quiet_on = was == Quiet::Off,
            });
        }));
        l.on_set_quiet_on(self.me.link(|p, on| p.tracking.change_care(|h| h.quiet_on = on)));
        l.on_set_stops_tracking(self.me.link(|p, on| {
            p.tracking.change_care(|h| (h.stops_tracking, h.tracks_anyway) = (on, false));
        }));
        l.on_set_care_full(self.me.link(|p, on| p.tracking.change_care(|h| h.quiet_in_full = on)));
        l.on_set_care_calls(self.me.link(|p, on| p.tracking.change_care(|h| h.quiet_in_calls = on)));
        l.on_set_care_games(self.me.link(|p, on| p.tracking.change_care(|h| h.quiet_in_games = on)));
        l.on_add_quiet(self.me.link(QuietPage::add));
        l.on_remove_quiet(self.me.link(QuietPage::remove));
    }

    fn fill(&self, views: &Views) {
        let s = self.saved.settings().borrow();
        let h = &s.health;
        let paused = paused_until(h.paused_until);
        let (entries, rows) = self.list(h).into_iter().unzip();
        self.entries.replace(entries);
        put_all(&self.rows, rows);
        views.each(|l| {
            l.set_care_paused(paused.clone());
            l.set_quiet_on(h.quiet_on);
            l.set_stops_tracking(h.stops_tracking);
            l.set_care_full(h.quiet_in_full);
            l.set_care_calls(h.quiet_in_calls);
            l.set_care_games(h.quiet_in_games);
            l.set_quiet_rules(h.quiet_apps.text().into());
        });
    }

    fn enter(&self, at: Place) {
        // The list shows names, and the rules have only files.
        let named = !self.saved.settings().borrow().health.quiet_apps.entries().is_empty();
        if at == Place::Settings && named && self.tracking.known.apps.borrow().is_empty() {
            self.tracking.ask(Ask::Apps);
        }
    }
}
