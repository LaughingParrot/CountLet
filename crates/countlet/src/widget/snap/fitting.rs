//! Whether TickLet fits where it sits, and the next way to find a place when the user says no.

use super::{bar_under, landing, Snap, Why};
use crate::{
    parts::message::Speaker,
    widget::seat::hwnd,
    win::{
        clock, program,
        reader::{Found, Look},
    },
};
use countlet_core::{
    finding::{after_no, Level, Next},
    note::Button,
    settings::Place,
};
use std::time::Duration;

/// What the user has said about its place in an app.
#[derive(Debug, Clone, PartialEq)]
pub struct Verdict {
    /// The key of the app.
    pub app: String,
    pub class: String,
    pub from: Level,
    /// The same one if it fits.
    pub to: Level,
    pub fits: bool,
}

/// It does not fit where it sat, and CountLet looks for a better place.
pub(super) struct Doubt {
    window: isize,
    app: String,
    class: String,
    from: Level,
    /// The place that was wrong: from the right end of the bar, and how wide TickLet was.
    off: i32,
    wide: i32,
    disc: bool,
    since: Duration,
}

/// A slow app that does not answer in this time is no reason to wait any longer.
const PATIENCE: Duration = Duration::from_secs(2);

impl Snap {
    /// The window over whose title bar it floats, if it may snap there.
    pub fn floats_over(&self) -> Option<isize> {
        if self.stage.seat.is_taken() || self.stage.sight.is_full() {
            return None;
        }
        self.read(|s| bar_under(&self.stage, s)).filter(|(_, taskbar)| !taskbar).map(|(h, _)| h.0 as isize)
    }

    /// The user knows better than CountLet that there is room, so from now on their place counts in this app.
    pub(super) fn sit_by_hand(&self, found: Found, held: bool) {
        let Look::Bar(bar) = found.bar else { return };
        if held || self.floats_over() != Some(found.window) {
            return;
        }
        if self.read(|s| s.is_excepted(&found.app)) {
            return self.stage.say("Snapping is off for this app");
        }
        let Some(t) = landing(&self.stage, hwnd(found.window), false, (found.app, bar, found.by)) else { return };
        self.set_place(Place::TitleBar);
        self.sync();
        self.sit_where_put(t);
        self.fits();
    }

    /// It fits where it is: the same way and the same place the next time.
    pub fn fits(&self) {
        if let Some(window) = self.floats_over() {
            return self.ask_bar(window, Why::Here);
        }
        if let Some((window, app, by, off)) = self.stage.seat.with(|s| (s.window, s.app.clone(), s.by, s.off)) {
            self.write(|s| {
                s.set_level(&app, by);
                s.remember(&app, off);
            });
            self.stage.saved.changed();
            self.settled.send(Verdict { app, class: program::class(hwnd(window)), from: by, to: by, fits: true });
        }
    }

    /// It does not. The next way is tried, and the one after that if it leads to the same place.
    pub fn does_not_fit(&self) {
        // While it floats, it just goes on floating.
        let wide = self.stage.body.shape().w;
        let doubt = self.stage.seat.with(|s| Doubt {
            window: s.window,
            app: s.app.clone(),
            class: program::class(hwnd(s.window)),
            from: s.by,
            off: s.off,
            wide,
            disc: s.disc,
            since: clock::now(),
        });
        let Some(from) = doubt.as_ref().map(|d| d.from) else { return };
        self.doubt.replace(doubt);
        self.after(from);
    }

    /// This way was wrong.
    fn after(&self, level: Level) {
        let next = self.doubt.borrow().as_ref().map(|d| self.read(|s| after_no(level, &d.class, s.finding, s.pictures)));
        match next {
            Some(Next::Use(level)) => self.use_level(level),
            Some(Next::AskForPicture) => self.wants_picture.send(()),
            None => {}
        }
    }

    /// The answer to that question. Without one, it only floats.
    pub fn allow_pictures(&self, answer: Option<Button>) {
        self.write(|s| s.pictures = answer.map(|b| b == Button::Main).or(s.pictures));
        self.use_level(if answer == Some(Button::Main) { Level::Picture } else { Level::Hand });
    }

    /// Looks again in the app it sat in, and forgets the place it had there.
    fn use_level(&self, level: Level) {
        let Some((window, app)) = self.doubt.borrow_mut().as_mut().map(|d| {
            d.since = clock::now();
            (d.window, d.app.clone())
        }) else {
            return self.stage.saved.changed();
        };
        self.write(|s| {
            s.set_level(&app, level);
            s.forget_spot(&app);
        });
        if !self.stage.seat.is_in(window) {
            // The user is elsewhere by now. It counts the next time.
            self.doubt.take();
        } else if level == Level::Hand {
            // Not on the same spot of the screen, which was the wrong one.
            self.float_again();
            self.no_room.set(window);
            self.settle_on(level);
        } else {
            self.ask_bar(window, Why::Next(level));
        }
        self.stage.saved.changed();
    }

    /// What the next way has found. The same place again is as wrong as before.
    pub(super) fn better_or_next(&self, found: Found, level: Level, held: bool) {
        let old = self.doubt.borrow().as_ref().map(|d| (d.window, d.off, d.wide, d.disc));
        let Some((window, off, wide, disc)) = old else { return };
        if held || self.stage.sight.is_full() || !self.stage.seat.is_in(window) {
            self.doubt.take();
            return;
        }
        let Look::Bar(bar) = found.bar else { return self.after(level) };
        self.misplaced.set(true);
        match self.seat_in(window, found.app, bar, found.by) {
            Some(s) if s.disc != disc || (s.off - off).abs() * 4 > wide => {
                self.sit(s);
                self.settle_on(level);
            }
            _ => self.after(level),
        }
    }

    fn settle_on(&self, level: Level) {
        if let Some(d) = self.doubt.take() {
            self.settled.send(Verdict { app: d.app, class: d.class, from: d.from, to: level, fits: false });
        }
    }

    /// The next way has not answered yet.
    pub(super) fn wait_for_better(&self, level: Level) {
        if self.doubt.borrow().as_ref().is_none_or(|d| clock::now() > d.since + PATIENCE) {
            self.asked.set(None);
            self.after(level);
        }
    }
}
