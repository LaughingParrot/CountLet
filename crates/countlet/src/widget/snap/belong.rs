//! Where TickLet belongs: the window it was put on, or the app in use, and what happens while that is covered. Putting
//! it somewhere never changes which app is in use.

use super::{bar_under, Snap, Why, TRIES};
use crate::{
    widget::seat::{hwnd, Sitting},
    win::{bars, screens, window},
};
use countlet_core::{gaps, gaps::Bar, geometry::Rect, settings::Place};
use windows::Win32::Foundation::HWND;

/// The window whose title bar it returns to.
pub(super) struct Home {
    /// Its place there while nothing covers it.
    pub seat: Sitting,
    /// With Follow on, it was put there while the user was in this window. Zero without Follow.
    pub during: isize,
    /// Where the window was seen last.
    pub screen: Option<Rect>,
}

/// What was over the bars at the last look: the window and its place.
pub(super) type Covers = Vec<(isize, Rect)>;

fn screen_of(r: Rect) -> Option<Rect> {
    screens::screen_at((r.x + r.w / 2, r.y + r.h / 2)).map(|s| s.all)
}

impl Snap {
    fn follows(&self) -> bool {
        self.read(|s| s.follow)
    }

    /// The app in front. Nothing while that is the desktop, Start or CountLet itself.
    pub(super) fn app_in_front(&self) -> Option<isize> {
        let h = window::whole_app(window::front_window());
        (!window::ours_in_front() && bars::is_in_use(h)).then_some(h.0 as isize)
    }

    /// The app that the user used last, if it is still there.
    pub fn last_app(&self) -> Option<HWND> {
        Some(hwnd(self.work.get())).filter(|h| !h.is_invalid() && window::is_there(*h))
    }

    /// It sits in the app in use.
    pub fn is_at_work(&self) -> bool {
        self.work.get() != 0 && self.stage.seat.is_in(self.work.get())
    }

    pub(super) fn note_work(&self) {
        if let Some(id) = self.app_in_front() {
            self.work.set(id);
            let ended = self.home.borrow().as_ref().is_some_and(|h| h.during != 0 && h.during != id);
            if ended {
                self.home.take();
            }
        }
    }

    /// The part of a window where its title bar is.
    fn strip(window: HWND, bar: &Bar) -> Option<Rect> {
        let f = window::frame(window)?;
        Some(Rect::new(f.x, f.y + bar.top, f.w, bar.height))
    }

    fn above(&self, window: HWND, part: Rect) -> Covers {
        bars::above(window, part, self.stage.settings_window()).into_iter().map(|(h, r)| (h.0 as isize, r)).collect()
    }

    /// The bar without what other windows cover of it.
    pub(super) fn open_part(&self, window: HWND, bar: &Bar) -> Bar {
        let Some(strip) = Self::strip(window, bar) else { return bar.clone() };
        let covered: Vec<_> = self.above(window, strip).iter().map(|(_, r)| (r.x - strip.x, r.x + r.w - strip.x)).collect();
        Bar { free: gaps::uncovered(&bar.free, &covered), ..bar.clone() }
    }

    /// Its place on that window can be seen.
    pub(super) fn is_clear(&self, s: &Sitting) -> bool {
        let h = hwnd(s.window);
        self.can_sit_in(h) && self.stage.rect_of(s).is_some_and(|r| self.above(h, r).is_empty())
    }

    /// Something lies over a part of this title bar.
    pub(super) fn is_covered(&self, s: &Sitting) -> bool {
        Self::strip(hwnd(s.window), &s.bar).is_none_or(|r| !self.above(hwnd(s.window), r).is_empty())
    }

    /// It sits in this title bar now. Without Follow it belongs there from now on, unless it only waits there.
    pub(super) fn settled_in(&self, new: &Sitting) {
        if new.taskbar || self.place_now() != Place::TitleBar || self.visiting.get() != 0 || self.placing.get() != 0 {
            return;
        }
        let covered = self.is_covered(new);
        let mut home = self.home.borrow_mut();
        match home.as_mut() {
            Some(h) if h.seat.window == new.window && !covered => h.seat = new.clone(),
            None if !self.follows() => *home = Some(Home { seat: new.clone(), during: 0, screen: window::frame(hwnd(new.window)).and_then(screen_of) }),
            _ => {}
        }
    }

    /// The user has put it on this window.
    pub(super) fn put_on(&self, s: &Sitting) {
        self.home.take();
        self.note_work();
        let during = if self.follows() { self.work.get() } else { 0 };
        if !s.taskbar && !(self.follows() && (during == s.window || during == 0)) {
            let screen = window::frame(hwnd(s.window)).and_then(screen_of);
            self.home.replace(Some(Home { seat: s.clone(), during, screen }));
        }
    }

    /// The app in use, if TickLet should be there but is not: its window was still opening, or partly
    /// covered, when the user went to it.
    fn missed(&self) -> Option<isize> {
        let waits = self.settle.running() || !self.follows() || self.home.borrow().is_some();
        let id = self.app_in_front().filter(|_| !waits)?;
        let done = self.stage.seat.is_in(id) || self.caught.get() == (id, TRIES);
        (!done && !self.rests_during(id) && self.can_sit_in(hwnd(id))).then_some(id)
    }

    /// Sees what no event tells: that something covers its title bar, or does not any more. It acts once that is still.
    pub(super) fn look(&self) {
        let stage = &self.stage;
        let busy = stage.grip.is_moving() || stage.seat.hopping.get() || stage.sight.is_full() || self.placing.get() != 0;
        // The settings care for themselves, and a panel of CountLet changes nothing.
        let ours = window::ours_in_front() || stage.is_inside();
        if self.place_now() != Place::TitleBar || stage.is_off() || busy || ours || self.visiting.get() != 0 || self.asked.get().is_some() {
            return;
        }
        self.note_work();
        if let Some(h) = self.home.borrow_mut().as_mut() {
            let seen = window::frame(hwnd(h.seat.window)).filter(|_| self.can_sit_in(hwnd(h.seat.window)));
            h.screen = seen.and_then(screen_of).or(h.screen);
        }
        if let Some(id) = self.missed() {
            let (before, tries) = self.caught.get();
            self.caught.set((id, if before == id { tries + 1 } else { 1 }));
            return self.go_to(id);
        }
        let home = self.home.borrow().as_ref().map(|h| h.seat.clone());
        let seat = stage.seat.get().filter(|s| !s.taskbar && s.window != 0);
        let over = |s: &Option<Sitting>| -> Covers {
            let strip = s.as_ref().and_then(|s| Self::strip(hwnd(s.window), &s.bar).map(|r| (hwnd(s.window), r)));
            strip.map(|(h, r)| self.above(h, r)).unwrap_or_default()
        };
        let now = (over(&seat), over(&home));
        if self.covers.replace(now.clone()) != now {
            return;
        }
        let back = home.filter(|h| self.is_clear(h));
        match (seat, back) {
            // It has slid aside, and its own place is free again.
            (Some(s), Some(h)) if s.window == h.window => {
                if (s.off, s.disc) != (h.off, h.disc) {
                    self.sit(h);
                }
            }
            (_, Some(h)) if self.no_room.get() != h.window => self.ask_bar(h.window, Why::Switch(0)),
            (Some(s), _) if !self.is_clear(&s) => self.sit_if_room(s.window, s.app, s.bar, s.by),
            _ => {}
        }
    }

    /// Everything that is free in this bar is covered: to the app in use, or to what is on top there.
    pub(super) fn go_on_from(&self, from: isize, bar: &Bar) {
        let work = self.work.get();
        if self.follows() && work != from && self.can_sit_in(hwnd(work)) {
            return self.move_on(Some(hwnd(work)), from);
        }
        let covers = Self::strip(hwnd(from), bar).map(|r| self.above(hwnd(from), r)).unwrap_or_default();
        // A window such as Save belongs to an app. That app counts, unless it is this one.
        let top = covers.iter().map(|(h, _)| hwnd(*h)).find(|h| bars::is_app(*h));
        self.move_on(top.filter(|h| self.can_sit_in(*h)), from);
    }

    fn move_on(&self, to: Option<HWND>, from: isize) {
        match to {
            Some(h) if self.stage.seat.is_in(h.0 as isize) => {}
            Some(h) => self.ask_bar(h.0 as isize, Why::Switch(0)),
            None => self.let_go(from),
        }
    }

    /// Back to the window it belongs to, or else to what is on top of the same screen. Gives whether there is one.
    pub(super) fn go_where_it_belongs(&self) -> bool {
        let (home, screen) = self.home.borrow().as_ref().map_or((None, None), |h| (Some(h.seat.clone()), h.screen));
        let home = home.filter(|h| self.is_clear(h)).map(|h| hwnd(h.window));
        let own = || screen_of(self.stage.body.shape());
        let to = home.or_else(|| match (self.follows(), screen.or_else(own)) {
            (true, _) => match self.app_in_front().map(hwnd) {
                // Without a title bar in the app in use it floats.
                Some(h) => Some(h).filter(|h| self.can_sit_in(*h)),
                None => bars::top_window(),
            },
            (false, Some(screen)) => bars::top_on(screen).filter(|h| self.can_sit_in(*h)),
            (false, None) => None,
        });
        if let Some(h) = to {
            self.ask_bar(h.0 as isize, Why::Switch(0));
        }
        to.is_some()
    }

    /// The window it sat in has closed, is minimised or on another desktop.
    pub(super) fn seat_is_gone(&self, id: isize) {
        let closed = !window::is_minimised(id) && !(window::is_there(hwnd(id)) && bars::is_cloaked(hwnd(id)));
        let was_home = self.home.borrow().as_ref().is_some_and(|h| h.seat.window == id);
        if closed {
            self.was_at.borrow_mut().remove(&id);
        }
        if closed && was_home {
            self.home.take();
        }
        if closed && was_home && !self.follows() {
            return self.stay_as_floating();
        }
        if !self.go_where_it_belongs() {
            self.let_go(id);
        }
    }

    /// Its window has closed: it floats at this place from now on, unless it lies on another title bar.
    fn stay_as_floating(&self) {
        self.set_place(Place::Free);
        self.let_go(0);
        self.stage.keep_floating();
        self.sync();
        if let Some(h) = self.read(|s| bar_under(&self.stage, s)).filter(|(_, taskbar)| !taskbar).map(|(h, _)| h) {
            self.ask_bar(h.0 as isize, Why::Near);
        }
        self.stage.saved.changed();
    }

    // ---- A title bar or the taskbar that can be seen in full screen ----

    /// It goes there only as long as this app fills the screen.
    pub(super) fn visit(&self, full: isize, s: Sitting) {
        if s.taskbar || self.place_now() != Place::TitleBar || !self.follows() {
            self.visiting.set(full);
        }
        self.sit(s);
        self.sync();
    }

    /// The app does not fill the screen any more, or another one is in use.
    pub fn end_visit(&self) {
        let full = self.visiting.get();
        if full == 0 || self.stage.grip.is_moving() {
            return;
        }
        let fills = window::frame(hwnd(full)).is_some_and(bars::is_whole_screen) && window::is_open(hwnd(full));
        if fills && self.app_in_front().is_none_or(|h| h == full) {
            return;
        }
        self.visiting.set(0);
        self.watch.take();
        self.stage.get_up();
        self.sync();
        self.return_to_place();
    }
}
