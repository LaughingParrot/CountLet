//! Whether TickLet fits where it sits, and the next way to find a place when the user says no.

use super::{bar_under, landing, Snap, Why};
use crate::{
    parts::message::Speaker,
    widget::seat::{hwnd, Sitting},
    win::{
        clock, program,
        reader::{Found, Look},
    },
};
use countlet_core::{
    finding::{after_no, ways, Level, Next},
    note::Button,
    settings::{kept_for, Place},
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
    /// The place was saved too.
    pub keeps_place: bool,
}

/// It does not fit where it sat, and CountLet looks for a better place.
pub(super) struct Doubt {
    window: isize,
    app: String,
    class: String,
    from: Level,
    /// The place that was wrong. None if it floated over the title bar.
    place: Option<Wrong>,
    since: Duration,
}

/// From the right end of the bar, and how wide TickLet was.
#[derive(Clone, Copy)]
struct Wrong {
    off: i32,
    wide: i32,
    disc: bool,
}

impl Wrong {
    fn is_like(&self, s: &Sitting) -> bool {
        s.disc == self.disc && (s.off - self.off).abs() * 4 <= self.wide
    }
}

/// The key of the program behind a window.
fn app_of(window: isize) -> Option<String> {
    pretend!(|d| d.is_other(hwnd(window)).then(|| crate::win::pretend::EDITOR.into()));
    match program::behind(hwnd(window)) {
        program::Seen::App(p) => Some(p.key()),
        _ => None,
    }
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
            let keeps_place = self.read(|s| s.spot(&app).is_some());
            self.settled.send(Verdict { app, class: program::class(hwnd(window)), from: by, to: by, fits: true, keeps_place });
        }
    }

    /// The window that "Fits here?" is about: the one it sits in, or floats over.
    pub fn asks_about(&self) -> Option<isize> {
        self.stage.seat.title_bar().map(|h| h.0 as isize).or_else(|| self.floats_over())
    }

    pub fn app_asked_about(&self) -> Option<String> {
        self.stage.seat.with(|s| s.app.clone()).or_else(|| app_of(self.floats_over()?))
    }

    /// It does not. The next way is tried, and the one after that if it leads to the same place.
    pub fn does_not_fit(&self) {
        let doubt = self.doubt_here();
        let Some((from, app)) = doubt.as_ref().map(|d| (d.from, d.app.clone())) else { return };
        if self.read(|s| s.is_excepted(&app)) {
            return self.stage.say("Snapping is off for this app");
        }
        self.settle.stop();
        self.doubt.replace(doubt);
        self.after(from);
    }

    fn doubt_here(&self) -> Option<Doubt> {
        let wide = self.stage.body.shape().w;
        if self.stage.seat.is_taken() {
            return self.stage.seat.with(|s| Doubt {
                window: s.window,
                app: s.app.clone(),
                class: program::class(hwnd(s.window)),
                from: s.by,
                place: Some(Wrong { off: s.off, wide, disc: s.disc }),
                since: clock::now(),
            });
        }
        // Everything that is allowed there was tried before it floated.
        let window = self.floats_over()?;
        let (app, class) = (app_of(window)?, program::class(hwnd(window)));
        let from = self.read(|s| ways(s.finding, kept_for(&s.levels, &app), &class)).last().copied()?;
        Some(Doubt { window, app, class, from, place: None, since: clock::now() })
    }

    /// It still is where the user has said no.
    fn is_still_at(&self, d: (isize, bool)) -> bool {
        if d.1 { self.stage.seat.is_in(d.0) } else { self.floats_over() == Some(d.0) }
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
        let Some((window, app, sat)) = self.doubt.borrow_mut().as_mut().map(|d| {
            d.since = clock::now();
            (d.window, d.app.clone(), d.place.is_some())
        }) else {
            return self.stage.saved.changed();
        };
        self.write(|s| {
            s.set_level(&app, level);
            s.forget_spot(&app);
        });
        if !self.is_still_at((window, sat)) {
            // The user is elsewhere by now. It counts the next time.
            self.doubt.take();
        } else if level == Level::Hand && !sat {
            self.no_room.set(window);
            self.settle_on(level);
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
        let old = self.doubt.borrow().as_ref().map(|d| (d.window, d.place));
        let Some((window, place)) = old else { return };
        if held || self.stage.sight.is_full() || !self.is_still_at((window, place.is_some())) {
            self.doubt.take();
            return;
        }
        let Look::Bar(bar) = found.bar else { return self.after(level) };
        let better = match place {
            Some(wrong) => {
                self.misplaced.set(true);
                self.seat_in(window, found.app, bar, found.by).filter(|s| !wrong.is_like(s))
            }
            // As near as possible to where the user has let it go.
            None => {
                let open = self.open_part(hwnd(window), &bar);
                landing(&self.stage, hwnd(window), false, (found.app, open, found.by)).map(|s| Sitting { bar, ..s })
            }
        };
        let Some(s) = better else { return self.after(level) };
        if place.is_none() {
            self.set_place(Place::TitleBar);
            self.put_on(&s);
        }
        self.sit(s);
        self.settle_on(level);
    }

    fn settle_on(&self, level: Level) {
        if let Some(d) = self.doubt.take() {
            self.settled.send(Verdict { app: d.app, class: d.class, from: d.from, to: level, fits: false, keeps_place: false });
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
