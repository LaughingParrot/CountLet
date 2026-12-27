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
    signal::{Me, Signal},
    win::{
        bars, clock,
        follow::{Front, Watch},
        program,
        reader::{For, Found, Look, Reader, Rules},
        screens,
        window,
    },
};
use countlet_core::{
    note::Button,
    finding::{after_no, Finding, Level, Next},
    gaps::{Bar, Spot},
    geometry::{keep_visible, Anchor, Rect},
    settings::{file_of, Choice, Place, SnapSettings},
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
    /// It floats over the user's work and could go up into this title bar.
    Aside,
    /// The settings window fills the screen, and this is the taskbar.
    Rest,
    /// The user has said no, and this is the next way.
    Next(Level),
}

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
struct Doubt {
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

/// Whether the settings window keeps it away from its place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Held {
    No,
    Beside,
    Taskbar,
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
    /// The user has said that it does not fit, so where it is now is no reason to stay there.
    misplaced: Cell<bool>,
    doubt: RefCell<Option<Doubt>>,
    /// How TickLet finds its place in an app now.
    pub settled: Signal<Verdict>,
    /// The user has to be asked first whether CountLet may look at a picture.
    pub wants_picture: Signal,
    /// There is no room for it in the title bar that was asked to get it out of the way.
    no_way_up: Signal<isize>,
    held: Cell<Held>,
    /// The taskbar has no room for it.
    no_rest: Signal,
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
            misplaced: Cell::new(false),
            doubt: RefCell::default(),
            settled: Signal::default(),
            wants_picture: Signal::default(),
            no_way_up: Signal::default(),
            held: Cell::new(Held::No),
            no_rest: Signal::default(),
        })
    }

    pub fn no_way_up(&self) -> &Signal<isize> {
        &self.no_way_up
    }

    pub fn no_rest(&self) -> &Signal {
        &self.no_rest
    }

    pub fn held(&self) -> Held {
        self.held.get()
    }

    fn read<T>(&self, f: impl FnOnce(&SnapSettings) -> T) -> T {
        f(&self.stage.saved.settings().borrow().snap)
    }

    fn write(&self, f: impl FnOnce(&mut SnapSettings)) {
        f(&mut self.stage.saved.settings().borrow_mut().snap);
    }

    pub fn place_now(&self) -> Place {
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
                self.ask_bar(window, Why::Switch(TRIES));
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
        if off || place == Place::Free && self.held.get() != Held::Taskbar {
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
            self.ask_bar(h.0 as isize, Why::Switch(tries));
        }
    }

    /// The taskbar the user chose, or the main one if that screen is gone.
    fn own_taskbar(&self) -> Option<HWND> {
        self.taskbar_on(self.read(|s| s.taskbar_at))
    }

    /// The taskbar on the screen with this point, or the main one.
    fn taskbar_on(&self, point: Option<(i32, i32)>) -> Option<HWND> {
        let all = bars::taskbars();
        let screen_of = |h: HWND| {
            let b = window::bounds(h)?;
            screens::screen_at((b.x + b.w / 2, b.y + b.h / 2)).map(|s| s.all)
        };
        let wanted = point.and_then(screens::screen_at).map(|s| s.all);
        let on: Vec<_> = all.iter().map(|h| screen_of(*h)).collect();
        all.get(same_screen(&on, wanted)).copied()
    }

    fn ask_bar(&self, window: isize, why: Why) {
        let what = match why {
            Why::Check => For::Check(self.stage.body.shape()),
            Why::Drag => For::Hand,
            Why::Switch(_) | Why::Aside | Why::Rest | Why::Next(_) => For::Place,
        };
        let size = room::in_title_bar(&self.stage);
        let rules = self.read(|s| Rules { finding: s.finding, levels: s.levels.clone(), size });
        let ticket = self.reader.borrow_mut().ask(window, what, rules);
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
            Place::Free if self.stage.seat.is_taken() && self.held.get() == Held::No => self.settle_then(SETTLE, Snap::come_down),
            _ => {}
        }
    }

    fn settle_then(&self, wait: Duration, then: impl Fn(&Snap) + 'static) {
        self.settle.start(TimerMode::SingleShot, wait, self.me.call(move |a| then(a)));
    }

    /// It went into a title bar only to be out of the way there. In another window it floats again.
    fn come_down(&self) {
        let front = window::front_window().0 as isize;
        if self.place_now() == Place::Free && self.held.get() == Held::No && !self.stage.grip.is_moving() && !window::ours_in_front() && !self.stage.seat.is_in(front) {
            self.float_again();
        }
    }

    /// It floats over the user's work in this window. Says with `no_way_up` if it cannot go into its title bar.
    pub fn go_up(&self, window: isize) {
        let h = hwnd(window);
        if self.place_now() == Place::Free && self.read(|s| s.title_bar) && bars::is_suitable(h) {
            self.ask_bar(window, Why::Aside);
        } else {
            self.no_way_up.send(window);
        }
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
        self.ask_bar(id, Why::Switch(0));
    }

    fn stay_above_taskbar(&self) {
        if let (Some(bar), Some(own)) = (self.stage.seat.taskbar(), self.stage.body.handle()) {
            self.stage.join_taskbar();
            if bars::is_behind(own, bar) {
                window::raise_over(own, bar);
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
            self.settle_then(SETTLE, move |a| a.ask_bar(id, Why::Switch(0)));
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
        let next = if taskbar || self.place_now() == Place::Free { None } else { bars::top_window().filter(|h| h.0 as isize != id) };
        match next {
            Some(h) if !self.stage.grip.is_moving() => self.ask_bar(h.0 as isize, Why::Switch(0)),
            _ => self.float_again(),
        }
    }

    /// Looks for changes that Windows does not report.
    fn check_bar(&self) {
        if self.stage.grip.is_moving() || self.stage.seat.hopping.get() || self.stage.sight.is_full() {
            return;
        }
        if let Some((_, Why::Next(level))) = self.asked.get() {
            let late = self.doubt.borrow().as_ref().is_none_or(|d| clock::now() > d.since + PATIENCE);
            if late {
                self.asked.set(None);
                self.after(level);
            }
            return;
        }
        let seat = self.stage.seat.with(|s| s.window);
        match (seat, self.place_now()) {
            (_, Place::Free) if self.held.get() != Held::Taskbar => {}
            (Some(0), _) => self.float_again(),
            (Some(id), _) => {
                self.stay_above_taskbar();
                // The app may have changed between dark and light.
                self.stage.show_look();
                // Windows does not tell when the window in front becomes large enough.
                if self.read(|s| s.follow) {
                    let before = self.asked.get().map(|a| a.0);
                    self.look_at_front();
                    if self.asked.get().map(|a| a.0) != before {
                        return;
                    }
                }
                self.ask_bar(id, Why::Check);
            }
            (None, Place::Free) => {}
            (None, Place::Taskbar) => self.seek(TRIES),
            (None, Place::TitleBar) => {
                let h = window::front_window();
                if !self.can_sit_in(h) {
                    return;
                }
                let known = h.0 as isize == self.no_room.get();
                self.ask_bar(h.0 as isize, if known { Why::Check } else { Why::Switch(TRIES) });
            }
        }
    }

    pub fn bar_found(&self, found: Found) {
        self.reader.borrow_mut().answered(found.ticket);
        let Some((_, why)) = self.asked.get().filter(|(t, _)| *t == found.ticket) else { return };
        self.asked.set(None);
        let held = self.stage.grip.is_moving();
        if why == Why::Aside {
            return self.up_or_not(found, held);
        }
        if why == Why::Rest {
            return self.rest_or_not(found, held);
        }
        if let Why::Next(level) = why {
            return self.better_or_next(found, level, held);
        }
        if why == Why::Drag {
            let bar = if let Look::Bar(b) = found.bar { Some((found.app, b, found.by)) } else { None };
            self.aim.learn(found.window, bar);
            if held {
                self.aim();
            }
            return;
        }
        let floats = self.place_now() == Place::Free && self.held.get() != Held::Taskbar;
        if held || floats || self.stage.sight.is_full() {
            return;
        }
        if !self.look_at_full_bar(found.window, &found.bar) {
            return;
        }
        match (found.bar, why) {
            (Look::Same, _) => {}
            (Look::Bar(bar), _) => {
                self.sit_if_room(found.window, found.app, bar, found.by);
                if self.full_bars.is_shown(found.window) && !self.stage.seat.is_in(found.window) {
                    self.full_bars.has_none(found.window);
                }
            }
            (Look::Unknown, Why::Switch(n)) if n < TRIES => {
                let id = found.window;
                self.settle_then(TRY_AGAIN, move |a| a.ask_bar(id, Why::Switch(n + 1)));
            }
            (Look::Unknown, Why::Switch(_)) => self.let_go(found.window),
            // A busy app may not answer for a moment. That is no reason to leave.
            (Look::Unknown, _) => {}
        }
    }

    // ---- Sitting down and getting up ----

    fn sit_if_room(&self, window: isize, app: String, bar: Bar, by: Level) {
        match self.seat_in(window, app, bar, by) {
            Some(s) => self.sit(s),
            None => self.let_go(window),
        }
    }

    /// Where it would sit in this bar, if it may and there is room.
    fn seat_in(&self, window: isize, app: String, bar: Bar, by: Level) -> Option<Sitting> {
        let taskbar = bars::is_taskbar(hwnd(window));
        let (excepted, spot) = self.read(|s| (s.is_excepted(&app), s.spot(&app)));
        let seat = &self.stage.seat;
        // Nobody but the user knows a place there.
        let unplaced = by == Level::Hand && spot.is_none() && !seat.is_in(window);
        if !taskbar && (excepted || unplaced) {
            return None;
        }
        // It may not snap there, so it only lies on it, as it is.
        let loose = taskbar && !self.read(|s| s.taskbar);
        let stays = seat.is_in(window) && !self.misplaced.take();
        let now = seat.with(|s| Spot { right: bar.width - s.off, disc: s.disc }).filter(|_| stays);
        let wanted = spot.map(|off| bar.width - off);
        let (spot, size) = room::find(&self.stage, &bar, room::wish(&self.stage, taskbar, loose), now, wanted)?;
        let off = bar.width - spot.right;
        Some(Sitting { window, taskbar, app, bar, off, disc: spot.disc, size, by, loose })
    }

    fn up_or_not(&self, found: Found, held: bool) {
        if held || self.stage.seat.is_taken() || self.stage.sight.is_full() || window::front_window().0 as isize != found.window {
            return;
        }
        let Look::Bar(bar) = found.bar else { return self.no_way_up.send(found.window) };
        match self.seat_in(found.window, found.app, bar, found.by) {
            Some(s) => self.sit(s),
            None => self.no_way_up.send(found.window),
        }
    }

    // ---- The settings window ----

    /// The settings window fills the screen with this place: it goes to the taskbar there, also if it may not snap.
    /// False if there is no taskbar.
    pub fn rest(&self, at: Rect) -> bool {
        let bar = self.taskbar_on(Some((at.x + at.w / 2, at.y + at.h / 2)));
        if let Some(h) = bar {
            self.ask_bar(h.0 as isize, Why::Rest);
        }
        bar.is_some()
    }

    fn rest_or_not(&self, found: Found, held: bool) {
        if held || self.stage.sight.is_full() {
            return;
        }
        let Look::Bar(bar) = found.bar else { return self.no_rest.send(()) };
        let Some(s) = self.seat_in(found.window, found.app, bar, found.by) else { return self.no_rest.send(()) };
        if let Some(h) = self.stage.seat.title_bar() {
            self.left.set(h.0 as isize);
        }
        self.held.set(Held::Taskbar);
        self.sit(s);
        self.sync();
    }

    /// It is on its way to a place beside the settings window.
    pub fn hold_beside(&self) {
        self.held.set(Held::Beside);
    }

    /// The settings window is not in the way any more.
    pub fn go_home(&self) {
        if self.asked.get().is_some_and(|(_, why)| why == Why::Rest) {
            self.asked.set(None);
        }
        if self.held.get() == Held::No {
            return;
        }
        self.settle.stop();
        self.travel.stop();
        self.watch.take();
        self.get_up();
        self.sync();
        self.return_to_place();
        self.stage.show_or_hide();
    }

    fn get_up(&self) -> Option<Sitting> {
        self.held.set(Held::No);
        self.stage.get_up()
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
            self.sit_if_room(s.window, s.app, s.bar, s.by);
        }
        self.follow_seat();
    }

    fn sit(&self, new: Sitting) {
        let stage = &self.stage;
        let (window, taskbar) = (new.window, new.taskbar);
        if !taskbar || self.held.get() == Held::Beside {
            self.held.set(Held::No);
        }
        let old = stage.sit(new);
        let same_bar = old.as_ref().is_some_and(|o| o.window == window);
        self.no_room.set(0);
        if !same_bar {
            self.watch.take();
            self.watch.replace(Some(Watch::new(window)));
        }
        if let Some(h) = stage.body.handle().filter(|_| taskbar) {
            // Not above everything: a break or the picture of a screenshot tool may cover the taskbar now.
            window::raise_over(h, hwnd(window));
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
        if self.get_up().is_none() {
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
        if self.get_up().is_some() {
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
        if let Some(s) = self.get_up() {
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
            Some(h) => self.ask_bar(h.0 as isize, Why::Switch(0)),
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
        self.doubt.take();
        self.aim.start();
        self.watch.take();
        self.travel.stop();
        self.get_up();
        self.left.set(0);
        self.astray.set(false);
        self.stage.show_look();
    }

    /// Shows where the widget would land.
    pub fn aim(&self) {
        let unknown = self.aim.look(&self.stage, &self.stage.saved.settings().borrow().snap);
        if let Some(id) = unknown {
            self.ask_bar(id, Why::Drag);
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
            if t.by == Level::Hand {
                s.set_level(&t.app, Level::Hand);
            }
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

    // ---- Whether it fits ----

    /// It fits where it sits: the same way and the same place the next time.
    pub fn fits(&self) {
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
            self.let_go(window);
            self.settle_on(level);
        } else {
            self.ask_bar(window, Why::Next(level));
        }
        self.stage.saved.changed();
    }

    /// What the next way has found. The same place again is as wrong as before.
    fn better_or_next(&self, found: Found, level: Level, held: bool) {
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
        self.misplaced.set(true);
        self.look_again();
        self.stage.saved.changed();
    }

    pub fn set_remember_places(&self, on: bool) {
        self.write(|s| s.set_remember_places(on));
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
        } else if self.held.get() == Held::Taskbar {
            self.refit();
        }
        self.stage.saved.changed();
    }
}

/// Whether both keys mean the same app. One of them can be only the file name.
fn is_same_app(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b) || (!a.contains('#') || !b.contains('#')) && file_of(a).eq_ignore_ascii_case(file_of(b))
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
