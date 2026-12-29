//! What the user chooses in the settings, and with the shortcut, about where TickLet sits.

use super::{Snap, Why};
use crate::{parts::message::Speaker, win::window};
use countlet_core::{
    finding::{Finding, Level},
    settings::{file_of, Choice, Place},
};

impl Snap {
    pub fn set_title_bar(&self, on: bool) {
        self.write(|s| s.title_bar = on);
        self.home.take();
        match (on, self.place_now()) {
            (true, Place::Free) => {
                self.set_place(Place::TitleBar);
                self.sync();
                self.seek(0);
            }
            (false, Place::TitleBar) => {
                self.set_place(Place::Free);
                self.sync();
                self.float_again();
            }
            _ => {}
        }
        self.stage.saved.changed();
    }

    pub fn set_follow(&self, on: bool) {
        self.write(|s| s.follow = on);
        self.sync();
        // Without Follow it stays with the window where it is now.
        self.home.take();
        if let Some(s) = self.stage.seat.get().filter(|_| !on) {
            self.settled_in(&s);
        }
        if on {
            // While CountLet's own window is in front, the one behind it counts.
            if window::ours_in_front() && self.place_now() == Place::TitleBar {
                self.seek(0);
            } else {
                self.look_at_front();
            }
        }
        self.stage.saved.changed();
    }

    /// The shortcut.
    pub fn toggle_follow(&self) {
        let (on, possible) = self.read(|s| (!s.follow, s.title_bar));
        if !possible {
            return self.stage.say("Turn on Snap to title bar first");
        }
        self.set_follow(on);
        self.stage.say(if on { "Following the active window" } else { "No longer following" });
    }

    /// The user has chosen this for some apps in the settings.
    pub fn choose(&self, apps: &[String], choice: Choice) {
        let here = self.stage.seat.with(|s| (s.app.clone(), s.off));
        self.write(|s| {
            for a in apps {
                s.choose(a, choice);
                // Where it is now is a good place to start from.
                if let Some((app, off)) = here.as_ref().filter(|(app, _)| choice == Choice::Way(Level::Hand) && is_same_app(app, a)) {
                    s.remember(app, *off);
                }
            }
        });
        if choice != Choice::Way(Level::Hand) && here.is_some_and(|(app, _)| apps.iter().any(|a| is_same_app(&app, a))) {
            // Where the old way had put it is no reason to stay there.
            self.misplaced.set(true);
        }
        self.exceptions_changed();
        if self.place_now() == Place::TitleBar {
            self.look_again();
        }
        self.stage.saved.changed();
    }

    /// So the question is answered for all apps.
    pub fn pictures_allowed(&self) -> bool {
        self.read(|s| s.finding == Finding::WithPicture || s.pictures == Some(true))
    }

    pub fn agree_to_pictures(&self) {
        self.write(|s| s.pictures = Some(true));
    }

    pub fn finds_with_picture(&self) -> bool {
        self.read(|s| s.finding == Finding::WithPicture)
    }

    pub fn set_finding(&self, f: Finding) {
        self.write(|s| s.finding = f);
        self.misplaced.set(self.stage.seat.with(|s| self.read(|r| r.level(&s.app).is_none())) == Some(true));
        self.look_again();
        self.stage.saved.changed();
    }

    /// As if TickLet had never been in this app, or in any.
    pub fn forget(&self, apps: Option<&[String]>) {
        self.write(|s| match apps {
            Some(all) => all.iter().for_each(|a| s.start_again(a)),
            None => {
                s.spots.clear();
                s.levels.clear();
                s.kept_out.clear();
                s.pictures = None;
            }
        });
        {
            let mut all = self.stage.saved.settings().borrow_mut();
            match apps {
                Some(some) => some.iter().for_each(|a| all.away.forget(a)),
                None => all.away.spots.clear(),
            }
        }
        // Only where it sits now can its place be a wrong one.
        let here = self.stage.seat.with(|s| !s.taskbar && apps.is_none_or(|all| all.iter().any(|a| is_same_app(&s.app, a))));
        if here == Some(true) {
            self.misplaced.set(true);
        }
        self.look_again();
        self.stage.saved.changed();
    }

    pub fn set_remember_places(&self, on: bool) {
        self.write(|s| s.set_remember_places(on));
        if !on {
            self.stage.saved.settings().borrow_mut().away.spots.clear();
        }
        self.stage.saved.changed();
    }

    fn look_again(&self) {
        match self.stage.seat.with(|s| (s.window, s.taskbar)) {
            Some((_, true)) => {}
            Some((window, _)) => self.ask_bar(window, Why::Switch(0)),
            None => self.seek(0),
        }
    }

    /// The list of apps without it has changed.
    pub fn exceptions_changed(&self) {
        let seat = self.stage.seat.with(|s| (!s.taskbar && self.read(|r| r.is_excepted(&s.app))).then_some(s.window));
        match seat {
            Some(Some(window)) => self.let_go(window),
            None if self.place_now() == Place::TitleBar => self.seek(0),
            _ => {}
        }
    }

    pub fn set_taskbar(&self, on: bool) {
        self.write(|s| s.taskbar = on);
        if !on && self.place_now() == Place::Taskbar {
            self.set_place(Place::Free);
            // Just above the taskbar.
            self.let_go(0);
            self.stage.keep_floating();
            self.sync();
        }
        self.stage.saved.changed();
    }
}

/// Whether both keys mean the same app. One of them can be only the file name.
fn is_same_app(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b) || (!a.contains('#') || !b.contains('#')) && file_of(a).eq_ignore_ascii_case(file_of(b))
}
