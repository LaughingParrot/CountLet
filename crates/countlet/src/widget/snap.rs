//! Chooses where the widget sits: in a title bar, in the taskbar, or floating.

mod belong;
mod choices;
mod fitting;
mod placing;

pub use fitting::Verdict;

use super::{
    aim::{bar_under, landing, Aim},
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
        reader::{For, Found, Look, Reader, Rules},
        screens,
        window,
    },
};
use countlet_core::{
    finding::{Finding, Level},
    gaps::{Bar, Spot},
    geometry::{keep_visible, Anchor, Rect},
    settings::{Place, SnapSettings},
};
use slint::{Timer, TimerMode};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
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
/// How often to look whether something covers its title bar.
const LOOK: Duration = Duration::from_millis(300);
/// The highest thing at the top of a full-screen app that can be a title bar.
const HIGHEST: f32 = 50.0;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Why {
    /// The user switched to this window, for the nth try.
    Switch(u8),
    Check,
    Drag,
    /// It floats over the user's work and could go up into this title bar.
    Aside,
    /// This app fills the screen, and may still show its title bar. Or it is the taskbar above that app.
    Full(isize),
    /// It floats where the title bar of a closed window was, and here is another one.
    Near,
    /// The user puts it there by hand now.
    Placing,
    /// It floats over this title bar, and the user has said that it fits there.
    Here,
    /// The user has said no, and this is the next way.
    Next(Level),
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
    doubt: RefCell<Option<fitting::Doubt>>,
    /// How TickLet finds its place in an app now.
    pub settled: Signal<Verdict>,
    /// The user has to be asked first whether CountLet may look at a picture.
    pub wants_picture: Signal,
    /// There is no room for it in the title bar that was asked to get it out of the way.
    no_way_up: Signal<isize>,
    /// The one before it was picked up, for the case that it is only put into the settings.
    lifted_from: RefCell<Option<belong::Home>>,
    /// The window it returns to.
    home: RefCell<Option<belong::Home>>,
    /// The app that was used last.
    work: Cell<isize>,
    covers: RefCell<(belong::Covers, belong::Covers)>,
    look: Timer,
    /// The app that fills the screen while it is a guest in its title bar, or in the taskbar above it.
    visiting: Cell<isize>,
    /// The window in which the user puts it by hand now.
    placing: Cell<isize>,
    before: RefCell<placing::Before>,
    /// TickLet is in that title bar and can be moved.
    pub placing_ready: Signal,
    /// Another app is in use.
    pub work_changed: Signal,
    /// The window for placing by hand is gone.
    pub placing_lost: Signal,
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
            lifted_from: RefCell::default(),
            home: RefCell::default(),
            work: Cell::default(),
            covers: RefCell::default(),
            look: Timer::default(),
            visiting: Cell::default(),
            placing: Cell::default(),
            before: RefCell::default(),
            placing_ready: Signal::default(),
            work_changed: Signal::default(),
            placing_lost: Signal::default(),
        })
    }

    pub fn no_way_up(&self) -> &Signal<isize> {
        &self.no_way_up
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

    /// Whether the widget has a place although this window fills the screen, because its title bar can be seen, or else the
    /// taskbar.
    pub fn stays_in_full_screen(&self, window: isize) -> bool {
        self.sits_in_full_screen(window) || self.sits_in_taskbar_above(window)
    }

    fn sits_in_taskbar_above(&self, window: isize) -> bool {
        let bar = self.own_taskbar().filter(|b| self.read(|s| s.taskbar) && bars::taskbar_is_above(*b, hwnd(window)));
        let Some(bar) = bar.map(|b| b.0 as isize) else { return false };
        if !self.stage.seat.is_in(bar) && self.asked.get().is_none() {
            self.ask_bar(bar, Why::Full(window));
        }
        true
    }

    fn sits_in_full_screen(&self, window: isize) -> bool {
        self.full_bars.is_about(Some(window));
        if !self.read(|s| s.title_bar) {
            return false;
        }
        let now = clock::now();
        match self.full_bars.known(window, now) {
            Known::Shown | Known::Asked => true,
            Known::Without => false,
            // Reading a bar could disturb a game.
            Known::Nothing if self.stage.seat.is_in(window) || !bars::is_game(hwnd(window)) => {
                self.full_bars.ask(window, now);
                let inside = self.stage.seat.is_in(window) && self.place_now() == Place::TitleBar;
                self.ask_bar(window, if inside { Why::Switch(TRIES) } else { Why::Full(window) });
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
            Look::Unknown | Look::Full => false,
            Look::Bar(b) => self.stage.seat.with(|s| s.window != window || is_same_bar(&s.bar, b)).unwrap_or(shown),
        };
        if !same {
            self.full_bars.has_none(window);
        } else if asked {
            self.full_bars.has_one(window);
        }
        same
    }

    /// A screen was plugged in or unplugged, or has another size.
    pub fn screens_changed(&self) {
        let taskbar = self.stage.seat.taskbar();
        if taskbar.is_some() && self.place_now() == Place::Taskbar && taskbar != self.own_taskbar() {
            self.seek(0);
        } else {
            self.refit();
        }
    }

    /// Runs only what the settings need.
    pub fn sync(&self) {
        let place = self.place_now();
        let off = self.stage.is_off();
        // The quick panel is about the app that was used last, wherever TickLet is.
        let front = !off;
        {
            let mut f = self.front.borrow_mut();
            if front && f.is_none() {
                *f = Front::new();
            } else if !front {
                *f = None;
            }
        }
        if off || place != Place::TitleBar {
            self.look.stop();
        } else if !self.look.running() {
            self.look.start(TimerMode::Repeated, LOOK, self.me.call(|a| a.look()));
        }
        if off || place == Place::Free && self.visiting.get() == 0 {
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
            Why::Check => For::Check(self.stage.seat.is_in(window).then(|| self.stage.body.shape())),
            Why::Drag | Why::Here | Why::Placing => For::Hand,
            Why::Switch(_) | Why::Aside | Why::Full(_) | Why::Near | Why::Next(_) => For::Place,
        };
        let size = room::in_title_bar(&self.stage);
        let rules = self.read(|s| match why {
            Why::Here | Why::Placing => Rules { finding: Finding::ByHand, levels: BTreeMap::new(), size },
            _ => Rules { finding: s.finding, levels: s.levels.clone(), size },
        });
        let ticket = self.reader.borrow_mut().ask(window, what, rules);
        self.asked.set(Some((ticket, why)));
    }

    // ---- What Windows tells ----

    pub fn front_changed(&self) {
        let before = self.work.get();
        self.note_work();
        if self.work.get() != before {
            self.work_changed.send(());
        }
        if self.stage.grip.is_moving() || self.placing.get() != 0 {
            return;
        }
        match self.place_now() {
            Place::Taskbar => {
                self.stay_above_taskbar();
                self.settle_then(SETTLE, |a| a.stay_above_taskbar());
            }
            Place::TitleBar if self.read(|s| s.follow) => self.settle_then(SETTLE, Snap::look_at_front),
            Place::Free if self.stage.seat.is_taken() && self.visiting.get() == 0 => self.settle_then(SETTLE, Snap::come_down),
            _ => {}
        }
    }

    fn settle_then(&self, wait: Duration, then: impl Fn(&Snap) + 'static) {
        self.settle.start(TimerMode::SingleShot, wait, self.me.call(move |a| then(a)));
    }

    /// It went into a title bar only to be out of the way there. In another window it floats again.
    fn come_down(&self) {
        let front = window::front_window().0 as isize;
        if self.place_now() == Place::Free && self.visiting.get() == 0 && !self.stage.grip.is_moving() && !window::ours_in_front() && !self.stage.seat.is_in(front) {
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
        let busy = self.stage.grip.is_moving() || self.stage.sight.is_full() || self.visiting.get() != 0 || self.placing.get() != 0;
        if busy || self.place_now() != Place::TitleBar {
            return;
        }
        self.note_work();
        // While the desktop, Start or CountLet is in front, no app is in use, and it stays where it is.
        let Some(id) = self.app_in_front().or_else(|| Some(window::front_window().0 as isize).filter(|h| self.can_sit_in(hwnd(*h)))) else { return };
        // The user has put it elsewhere for the time in this app.
        if self.stage.seat.is_in(id) || self.home.borrow().is_some() {
            return;
        }
        if self.can_sit_in(hwnd(id)) {
            self.ask_bar(id, Why::Switch(0));
        } else {
            // An app without a title bar.
            self.let_go(id);
        }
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
        if self.placing.get() != 0 {
            return self.placing_lost.send(());
        }
        if self.visiting.get() != 0 {
            return self.end_visit();
        }
        // For the taskbar, the check looks for the new one once Explorer runs again.
        if taskbar || self.place_now() == Place::Free || self.stage.grip.is_moving() {
            return self.float_again();
        }
        self.seat_is_gone(id);
    }

    /// Looks for changes that Windows does not report.
    fn check_bar(&self) {
        if self.stage.grip.is_moving() || self.stage.seat.hopping.get() || self.stage.sight.is_full() || self.placing.get() != 0 {
            return;
        }
        if let Some((_, Why::Next(level))) = self.asked.get() {
            return self.wait_for_better(level);
        }
        let seat = self.stage.seat.with(|s| s.window);
        match (seat, self.place_now()) {
            (_, Place::Free) if self.visiting.get() == 0 => {}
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
                // Without Follow it waits for room in its own window first.
                let home = self.home.borrow().as_ref().map(|h| h.seat.clone()).filter(|_| !self.read(|s| s.follow));
                let h = match home {
                    Some(h) if self.is_clear(&h) => hwnd(h.window),
                    Some(_) => {
                        self.go_where_it_belongs();
                        return;
                    }
                    None => window::front_window(),
                };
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
        if let Why::Full(full) = why {
            return self.visit_or_not(found, full, held);
        }
        if why == Why::Near {
            return self.sit_near(found, held);
        }
        if why == Why::Placing {
            return self.begin_placing(found);
        }
        if why == Why::Here {
            return self.sit_by_hand(found, held);
        }
        if let Why::Next(level) = why {
            return self.better_or_next(found, level, held);
        }
        if why == Why::Drag {
            let taskbar = bars::is_taskbar(hwnd(found.window));
            let open = |b: Bar| if taskbar { b } else { self.open_part(hwnd(found.window), &b) };
            let bar = if let Look::Bar(b) = found.bar { Some((found.app, open(b), found.by)) } else { None };
            self.aim.learn(found.window, bar);
            if held {
                self.aim();
            }
            return;
        }
        let floats = self.place_now() == Place::Free && self.visiting.get() == 0 || self.placing.get() != 0;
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
            (Look::Full, _) => self.let_go(found.window),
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
        let whole = (!bars::is_taskbar(hwnd(window))).then(|| bar.clone());
        match self.seat_in(window, app, bar, by) {
            Some(s) => self.sit(s),
            None => match whole.filter(|b| self.open_part(hwnd(window), b) != *b) {
                Some(bar) => self.go_on_from(window, &bar),
                None => self.let_go(window),
            },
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
        let open = if taskbar { bar.clone() } else { self.open_part(hwnd(window), &bar) };
        let (spot, size) = room::find(&self.stage, &open, room::wish(&self.stage, taskbar, loose), now, wanted)?;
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

    /// What the app that fills the screen has at its top, or the taskbar above it.
    fn visit_or_not(&self, found: Found, full: isize, held: bool) {
        let bar = match found.bar {
            Look::Bar(bar) if !held && !self.stage.sight.is_full() => bar,
            _ => return self.full_bars.has_none(found.window),
        };
        let taskbar = bars::is_taskbar(hwnd(found.window));
        // The top of a film or of a website can look like a title bar, but is higher.
        if !taskbar && bar.height > self.stage.body.px(HIGHEST) {
            return self.full_bars.has_none(found.window);
        }
        match self.seat_in(found.window, found.app, bar, found.by) {
            Some(s) => {
                if !taskbar {
                    self.full_bars.has_one(found.window);
                }
                self.visit(full, s);
            }
            None => self.full_bars.has_none(found.window),
        }
    }

    fn sit_near(&self, found: Found, held: bool) {
        let Look::Bar(bar) = found.bar else { return };
        if held || self.place_now() != Place::Free || self.floats_over() != Some(found.window) || self.read(|s| s.is_excepted(&found.app)) {
            return;
        }
        let open = self.open_part(hwnd(found.window), &bar);
        let Some(t) = landing(&self.stage, hwnd(found.window), false, (found.app, open, found.by)) else { return };
        self.set_place(Place::TitleBar);
        self.sync();
        self.sit(Sitting { bar, ..t });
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
            if fitted == same_edge || stage.grip.is_pressed() {
                // The edge is chosen again when a drag ends.
                stage.body.set_shape(fitted);
            } else {
                stage.settle(fitted);
            }
            stage.place();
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
        self.settled_in(&new);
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

    /// No room: it floats at its usual place.
    fn let_go(&self, window: isize) {
        if self.stage.seat.is_taken() {
            self.float_again();
        } else if self.astray.replace(false) {
            self.travel.hop();
        }
        self.no_room.set(window);
    }

    /// Stays at the same spot of the screen and floats there.
    fn let_go_here(&self, window: isize) {
        self.no_room.set(window);
        if self.stage.get_up().is_none() {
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
        if self.stage.get_up().is_some() {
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
        self.visiting.set(0);
        if let Some(s) = self.stage.get_up() {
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
        if self.place_now() == Place::TitleBar && self.home.borrow().is_some() && self.go_where_it_belongs() {
            return;
        }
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
        self.stage.get_up();
        self.lifted_from.replace(self.home.take());
        self.visiting.set(0);
        self.left.set(0);
        self.astray.set(false);
        self.stage.show_look();
    }

    /// Shows where the widget would land.
    pub fn aim(&self) {
        let only = self.placing.get();
        if only != 0 && self.read(|s| bar_under(&self.stage, s)).is_none_or(|(h, _)| h.0 as isize != only) {
            return self.aim.rest();
        }
        let unknown = self.aim.look(&self.stage, &self.stage.saved.settings().borrow().snap);
        if let Some(id) = unknown {
            self.ask_bar(id, Why::Drag);
        }
    }

    /// The widget was let go. Gives whether it sits in a bar now.
    pub fn drop_in_bar(&self) -> bool {
        let (under, full) = (self.read(|s| bar_under(&self.stage, s)), self.aim.is_full());
        let target = self.aim.finish();
        if self.placing.get() != 0 {
            return self.placed(target);
        }
        if target.is_none() && under.is_some_and(|(_, taskbar)| !taskbar) && full {
            self.stage.say("There is no free space here, so TickLet floats");
        }
        self.set_place(match &target {
            None => Place::Free,
            Some(t) if t.taskbar => Place::Taskbar,
            Some(_) => Place::TitleBar,
        });
        self.sync();
        let Some(t) = target else { return false };
        self.sit_where_put(t);
        true
    }

    /// It was picked up, but only put into the settings. Out of sight it goes back to its place.
    pub fn put_back(&self) {
        self.aim.finish();
        self.home.replace(self.lifted_from.take());
        self.return_to_place();
    }

    /// The settings are under it now, not another window.
    pub fn aim_at_nothing(&self) {
        self.aim.rest();
    }

    /// The user has chosen this place.
    fn sit_where_put(&self, t: Sitting) {
        self.put_on(&t);
        let at = self.stage.rect_of(&t).filter(|_| t.taskbar).map(right_middle);
        self.write(|s| {
            s.remember(&t.app, t.off);
            s.taskbar_at = at.or(s.taskbar_at);
        });
        self.sit(t);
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
