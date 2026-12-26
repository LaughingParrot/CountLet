//! Chooses where the widget sits: in a title bar, in the taskbar, or floating.

use super::{
    aim::Aim,
    full_bar::{is_same_bar, FullBars, Known},
    room,
    seat::{frame_of, hwnd, Sitting},
    stage::{right_middle, Stage},
    travel::Travel,
};
use crate::{
    parts::message::Speaker,
    signal::Me,
    win::{
        bars::{self, Found, Look, Reader},
        clock,
        follow::{Front, Watch},
        screens,
        window,
    },
};
use countlet_core::{
    gaps::{Bar, Spot},
    geometry::{keep_visible, Anchor, Rect},
    settings::{Place, SnapSettings},
};
use slint::{Timer, TimerMode};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};
use windows::Win32::Foundation::HWND;

/// Quick switching passes many windows. The widget moves only once it has ended.
const SETTLE: Duration = Duration::from_millis(200);
/// A new window needs a moment until it has drawn its title bar.
const TRY_AGAIN: Duration = Duration::from_millis(400);
const TRIES: u8 = 4;
/// How often a bar is checked for changes that Windows does not report, such as a new tab.
const CHECK: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq)]
enum Why {
    /// The user switched to this window, for the nth try.
    Switch(u8),
    Check,
    Drag,
}

pub struct Snap {
    me: Me<Snap>,
    stage: Rc<Stage>,
    travel: Rc<Travel>,
    /// The window it sat in before a full-screen app came.
    left: Cell<isize>,
    /// The window in front that has no room for the widget, which therefore floats.
    no_room: Cell<isize>,
    asked: Cell<Option<(u64, Why)>>,
    reader: RefCell<Reader>,
    front: RefCell<Option<Front>>,
    watch: RefCell<Option<Watch>>,
    settle: Timer,
    check: Timer,
    /// Full screen has ended, and it waits far away from where it belongs.
    astray: Cell<bool>,
    aim: Aim,
    full_bars: FullBars,
}

impl Snap {
    pub fn new(stage: Rc<Stage>, travel: Rc<Travel>) -> Rc<Self> {
        Rc::new_cyclic(|me| Snap {
            me: Me::new(me),
            stage,
            travel,
            left: Cell::new(0),
            no_room: Cell::new(0),
            asked: Cell::new(None),
            reader: RefCell::default(),
            front: RefCell::new(None),
            watch: RefCell::new(None),
            settle: Timer::default(),
            check: Timer::default(),
            astray: Cell::new(false),
            aim: Aim::default(),
            full_bars: FullBars::default(),
        })
    }

    fn read<T>(&self, f: impl FnOnce(&SnapSettings) -> T) -> T {
        f(&self.stage.saved.settings().borrow().snap)
    }

    fn write(&self, f: impl FnOnce(&mut SnapSettings)) {
        f(&mut self.stage.saved.settings().borrow_mut().snap);
    }

    fn place_now(&self) -> Place {
        self.read(|s| s.place)
    }

    fn set_place(&self, p: Place) {
        self.write(|s| s.place = p);
    }

    /// The widget's window exists now.
    pub fn start(&self) {
        self.sync();
        self.seek(0);
    }

    /// It is on the screen again, and its bar may have changed meanwhile.
    pub fn wake(&self) {
        self.sync();
        if self.stage.is_off() {
            return;
        }
        if self.stage.seat.is_taken() {
            self.check_bar();
        } else {
            self.seek(0);
        }
    }

    fn can_sit_in(&self, h: HWND) -> bool {
        bars::is_suitable(h) || self.full_bars.is_shown(h.0 as isize) && bars::is_open_app(h)
    }

    /// Whether the widget keeps its seat although this window fills the screen, because its title bar is still there.
    pub fn stays_in_full_screen(&self, window: isize) -> bool {
        self.full_bars.is_about(Some(window));
        if self.place_now() != Place::TitleBar {
            return false;
        }
        let now = clock::now();
        match self.full_bars.known(window, now) {
            Known::Shown | Known::Asked => true,
            Known::Without => false,
            // Only the bar it sits in is read again. Reading one could disturb a game.
            Known::Nothing if self.stage.seat.is_in(window) => {
                self.full_bars.ask(window, now);
                self.ask_bar(window, Why::Switch(TRIES), false);
                true
            }
            Known::Nothing => false,
        }
    }

    pub fn full_screen_is_over(&self) {
        self.full_bars.is_about(None);
    }

    /// The window fills the screen, and this is what is at its top now. Gives whether the widget can go on sitting there.
    fn look_at_full_bar(&self, window: isize, look: &Look) -> bool {
        let (shown, asked) = (self.full_bars.is_shown(window), self.full_bars.is_asked(window));
        if !shown && !asked {
            return true;
        }
        let same = match look {
            Look::Same => true,
            Look::Unknown => false,
            Look::Bar(b) => self.stage.seat.with(|s| s.window != window || is_same_bar(&s.bar, b)).unwrap_or(shown),
        };
        if !same {
            self.full_bars.has_none(window);
        } else if asked {
            self.full_bars.has_one(window);
        }
        same
    }

    /// Runs only what the settings need.
    pub fn sync(&self) {
        let away = self.stage.saved.settings().borrow().away.is_active();
        let (place, follow) = self.read(|s| (s.place, s.follow));
        let off = self.stage.is_off();
        let front = !off && (away || place == Place::Taskbar || follow && place == Place::TitleBar);
        {
            let mut f = self.front.borrow_mut();
            if front && f.is_none() {
                *f = Front::new();
            } else if !front {
                *f = None;
            }
        }
        if off || place == Place::Free {
            self.check.stop();
            self.settle.stop();
            self.reader.borrow_mut().stop();
        } else if !self.check.running() {
            self.check.start(TimerMode::Repeated, CHECK, self.me.call(|a| a.check_bar()));
        }
    }

    /// Looks for a bar to sit in.
    fn seek(&self, tries: u8) {
        let found = match self.place_now() {
            Place::Free => None,
            Place::TitleBar => bars::top_window(),
            Place::Taskbar => self.own_taskbar(),
        };
        if let Some(h) = found {
            self.ask_bar(h.0 as isize, Why::Switch(tries), false);
        }
    }

    /// The taskbar the user chose, or the main one if that screen is gone.
    fn own_taskbar(&self) -> Option<HWND> {
        let all = bars::taskbars();
        let screen_of = |h: HWND| {
            let b = window::bounds(h)?;
            screens::screen_at((b.x + b.w / 2, b.y + b.h / 2)).map(|s| s.all)
        };
        let wanted = self.read(|s| s.taskbar_at).and_then(screens::screen_at).map(|s| s.all);
        let on: Vec<_> = all.iter().map(|h| screen_of(*h)).collect();
        all.get(same_screen(&on, wanted)).copied()
    }

    fn ask_bar(&self, window: isize, why: Why, unless_same: bool) {
        let cover = self.stage.body.handle().and_then(window::bounds).filter(|_| unless_same);
        let ticket = self.reader.borrow_mut().ask(window, cover);
        self.asked.set(Some((ticket, why)));
    }

    // ---- What Windows tells ----

    pub fn front_changed(&self) {
        if self.stage.grip.is_moving() {
            return;
        }
        match self.place_now() {
            Place::Taskbar => {
                self.stay_above_taskbar();
                self.settle_then(SETTLE, |a| a.stay_above_taskbar());
            }
            Place::TitleBar if self.read(|s| s.follow) => self.settle_then(SETTLE, Snap::look_at_front),
            _ => {}
        }
    }

    fn settle_then(&self, wait: Duration, then: impl Fn(&Snap) + 'static) {
        self.settle.start(TimerMode::SingleShot, wait, self.me.call(move |a| then(a)));
    }

    fn look_at_front(&self) {
        let h = window::front_window();
        let id = h.0 as isize;
        if self.stage.grip.is_moving() || self.place_now() != Place::TitleBar || self.stage.sight.is_full() || !self.can_sit_in(h) {
            return;
        }
        if self.stage.seat.is_in(id) {
            return;
        }
        self.ask_bar(id, Why::Switch(0), false);
    }

    fn stay_above_taskbar(&self) {
        if let (Some(bar), Some(own)) = (self.stage.seat.taskbar(), self.stage.body.handle()) {
            if bars::is_behind(own, bar) {
                window::raise(own);
            }
        }
    }

    pub fn window_moved(&self, id: isize) {
        Watch::handled();
        if !self.stage.seat.is_in(id) {
            return;
        }
        let Some((taskbar, width)) = self.stage.seat.with(|s| (s.taskbar, s.bar.width)) else { return };
        let Some(f) = frame_of(id, taskbar) else {
            // Too narrow now, or really gone.
            let open = window::is_open(hwnd(id)) && !bars::is_cloaked(hwnd(id));
            return if open { self.let_go(id) } else { self.window_gone(id) };
        };
        if taskbar {
            self.stage.show_or_hide();
        }
        self.follow_seat();
        if f.w != width {
            // Its buttons and tabs may be elsewhere now.
            self.settle_then(SETTLE, move |a| a.ask_bar(id, Why::Switch(0), false));
        }
    }

    pub fn window_gone(&self, id: isize) {
        if !self.stage.seat.is_in(id) {
            return;
        }
        let taskbar = self.stage.seat.with(|s| s.taskbar) == Some(true);
        self.stage.seat.lose_window();
        self.watch.take();
        // For the taskbar, the check looks for the new one once Explorer runs again.
        let next = if taskbar { None } else { bars::top_window().filter(|h| h.0 as isize != id) };
        match next {
            Some(h) if !self.stage.grip.is_moving() => self.ask_bar(h.0 as isize, Why::Switch(0), false),
            _ => self.float_again(),
        }
    }

    /// Looks for changes that Windows does not report.
    fn check_bar(&self) {
        if self.stage.grip.is_moving() || self.stage.seat.hopping.get() || self.stage.sight.is_full() {
            return;
        }
        let seat = self.stage.seat.with(|s| s.window);
        match (seat, self.place_now()) {
            (_, Place::Free) => {}
            (Some(0), _) => self.float_again(),
            (Some(id), _) => {
                self.stay_above_taskbar();
                // Windows does not tell when the window in front becomes large enough.
                if self.read(|s| s.follow) {
                    let before = self.asked.get().map(|a| a.0);
                    self.look_at_front();
                    if self.asked.get().map(|a| a.0) != before {
                        return;
                    }
                }
                self.ask_bar(id, Why::Check, true);
            }
            (None, Place::Taskbar) => self.seek(TRIES),
            (None, Place::TitleBar) => {
                let h = window::front_window();
                if !self.can_sit_in(h) {
                    return;
                }
                let known = h.0 as isize == self.no_room.get();
                self.ask_bar(h.0 as isize, if known { Why::Check } else { Why::Switch(TRIES) }, known);
            }
        }
    }

    pub fn bar_found(&self, found: Found) {
        self.reader.borrow_mut().answered(found.ticket);
        let Some((_, why)) = self.asked.get().filter(|(t, _)| *t == found.ticket) else { return };
        self.asked.set(None);
        let held = self.stage.grip.is_moving();
        if why == Why::Drag {
            let bar = if let Look::Bar(b) = found.bar { Some((found.app, b)) } else { None };
            self.aim.learn(found.window, bar);
            if held {
                self.aim();
            }
            return;
        }
        if held || self.place_now() == Place::Free || self.stage.sight.is_full() {
            return;
        }
        if !self.look_at_full_bar(found.window, &found.bar) {
            return;
        }
        match (found.bar, why) {
            (Look::Same, _) => {}
            (Look::Bar(bar), _) => {
                self.sit_if_room(found.window, found.app, bar);
                if self.full_bars.is_shown(found.window) && !self.stage.seat.is_in(found.window) {
                    self.full_bars.has_none(found.window);
                }
            }
            (Look::Unknown, Why::Switch(n)) if n < TRIES => {
                let id = found.window;
                self.settle_then(TRY_AGAIN, move |a| a.ask_bar(id, Why::Switch(n + 1), false));
            }
            (Look::Unknown, Why::Switch(_)) => self.let_go(found.window),
            // A busy app may not answer for a moment. That is no reason to leave.
            (Look::Unknown, _) => {}
        }
    }

    // ---- Sitting down and getting up ----

    fn sit_if_room(&self, window: isize, app: String, bar: Bar) {
        let taskbar = bars::is_taskbar(hwnd(window));
        if !taskbar && self.read(|s| s.is_excepted(&app)) {
            return self.let_go(window);
        }
        let seat = &self.stage.seat;
        let now = seat.with(|s| Spot { right: bar.width - s.off, disc: s.disc }).filter(|_| seat.is_in(window));
        let wanted = self.read(|s| s.spot(&app)).map(|off| bar.width - off);
        match room::find(&self.stage, &bar, taskbar, now, wanted) {
            Some((spot, size)) => {
                let off = bar.width - spot.right;
                self.sit(Sitting { window, taskbar, app, bar, off, disc: spot.disc, size });
            }
            None => self.let_go(window),
        }
    }

    /// Follows a change of size.
    pub fn take_size(&self) {
        let stage = &self.stage;
        if stage.seat.hopping.get() {
            return;
        }
        let r = stage.body.shape();
        if stage.seat.is_taken() {
            if (r.w, r.h) != stage.shape_size() {
                self.refit();
            }
        } else if stage.with_size(r) != r {
            let (same_edge, fitted) = (stage.with_size(r), stage.fitted());
            if fitted == same_edge {
                stage.body.set_shape(fitted);
            } else if stage.grip.is_pressed() {
                // The edge is chosen again when the drag ends.
                stage.body.set_shape(fitted);
                stage.place();
            } else {
                stage.settle(fitted);
                stage.place();
            }
        }
        stage.update_outline();
    }

    /// Another width may need another spot.
    pub fn refit(&self) {
        if let Some(s) = self.stage.seat.get().filter(|s| s.window != 0) {
            self.sit_if_room(s.window, s.app, s.bar);
        }
        self.follow_seat();
    }

    fn sit(&self, new: Sitting) {
        let stage = &self.stage;
        let (window, taskbar) = (new.window, new.taskbar);
        let old = stage.seat.put(new);
        let same_bar = old.as_ref().is_some_and(|o| o.window == window);
        self.no_room.set(0);
        if !same_bar {
            self.watch.take();
            self.watch.replace(Some(Watch::new(window)));
        }
        if let Some(h) = stage.body.handle().filter(|_| taskbar) {
            window::raise(h);
        }
        let Some(end) = stage.seat_rect() else { return self.window_gone(window) };
        let astray = self.astray.replace(false);
        if stage.seat.hopping.get() {
            // It is on its way and will arrive at this one.
            return;
        }
        let here = old.is_some() && right_middle(end) == right_middle(stage.body.shape());
        if (old.is_none() && !astray) || same_bar || here {
            self.travel.move_there(end, Anchor::Right, !here);
        } else {
            self.travel.hop();
        }
        self.sync();
        stage.show_or_hide();
    }

    /// No room: stays at the same spot of the screen and floats there.
    fn let_go(&self, window: isize) {
        self.no_room.set(window);
        if self.stage.seat.take().is_none() {
            if self.astray.replace(false) {
                self.travel.hop();
            }
            return;
        }
        self.watch.take();
        let end = keep_visible(self.stage.around(self.stage.body.shape()), &screens::work_areas());
        self.travel.move_there(end, self.stage.edge_for(end), true);
        self.stage.show_or_hide();
    }

    /// Goes back to where it floated last.
    fn float_again(&self) {
        if self.stage.seat.take().is_some() {
            self.watch.take();
            self.no_room.set(0);
            self.travel.hop();
            self.stage.show_or_hide();
        }
    }

    /// A full-screen app covers its bar.
    pub fn leave_seat(&self) {
        self.settle.stop();
        self.watch.take();
        if let Some(s) = self.stage.seat.take() {
            self.left.set(s.window);
        }
    }

    /// Goes where its window went.
    pub fn follow_seat(&self) {
        if let Some(r) = self.stage.seat_rect().filter(|_| !self.stage.seat.hopping.get()) {
            self.stage.put_shape(r, Anchor::Right);
            self.stage.place();
        }
    }

    /// Full screen is over.
    pub fn return_to_place(&self) {
        self.astray.set(true);
        let left = Some(hwnd(self.left.take())).filter(|h| bars::is_suitable(*h));
        let found = match self.place_now() {
            Place::Free => None,
            Place::Taskbar => self.own_taskbar(),
            Place::TitleBar if left.is_some() && !self.read(|s| s.follow) => left,
            Place::TitleBar => Some(window::front_window()).filter(|h| bars::is_suitable(*h)).or_else(bars::top_window),
        };
        match found {
            Some(h) => self.ask_bar(h.0 as isize, Why::Switch(0), false),
            None => {
                self.astray.set(false);
                self.travel.hop();
            }
        }
    }

    // ---- Dragging ----

    /// The widget is picked up. It floats as long as it is held.
    pub fn lift(&self) {
        self.settle.stop();
        self.asked.set(None);
        self.aim.start();
        self.watch.take();
        self.travel.stop();
        self.stage.seat.take();
        self.left.set(0);
        self.astray.set(false);
        self.stage.show_look();
    }

    /// Shows where the widget would land.
    pub fn aim(&self) {
        let unknown = self.aim.look(&self.stage, &self.stage.saved.settings().borrow().snap);
        if let Some(id) = unknown {
            self.ask_bar(id, Why::Drag, false);
        }
    }

    /// The widget was let go. Gives whether it sits in a bar now.
    pub fn drop_in_bar(&self) -> bool {
        let target = self.aim.finish();
        self.set_place(match &target {
            None => Place::Free,
            Some(t) if t.taskbar => Place::Taskbar,
            Some(_) => Place::TitleBar,
        });
        self.sync();
        let Some(t) = target else { return false };
        let at = self.stage.rect_of(&t).filter(|_| t.taskbar).map(right_middle);
        self.write(|s| {
            s.remember(&t.app, t.off);
            s.taskbar_at = at.or(s.taskbar_at);
        });
        self.sit(t);
        true
    }

    // ---- What the user chooses ----

    pub fn set_title_bar(&self, on: bool) {
        self.write(|s| s.title_bar = on);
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

    /// The list of apps without it has changed.
    pub fn exceptions_changed(&self) {
        let seat = self.stage.seat.with(|s| (!s.taskbar && self.read(|r| r.is_excepted(&s.app))).then_some(s.window));
        match seat {
            Some(Some(window)) => {
                self.let_go(window);
                self.stage.keep_floating();
            }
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

/// Which of these is on the wanted screen. The first one if none is.
fn same_screen(on: &[Option<Rect>], wanted: Option<Rect>) -> usize {
    on.iter().position(|s| s.is_some() && *s == wanted).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chosen_taskbar_is_found_again() {
        let screens = [Some(Rect::new(0, 0, 1920, 1080)), None, Some(Rect::new(1920, 0, 1920, 1080))];
        assert_eq!(same_screen(&screens, screens[2]), 2);
        assert_eq!(same_screen(&screens, Some(Rect::new(-800, 0, 800, 600))), 0, "that screen is gone");
        assert_eq!(same_screen(&screens, None), 0);
        assert_eq!(same_screen(&[], screens[0]), 0);
    }
}
