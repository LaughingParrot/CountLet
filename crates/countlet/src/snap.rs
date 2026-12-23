//! Where the widget sits: in a title bar, in the taskbar, or floating.

use crate::{
    app::App,
    win::{
        bars::{self, Found, Look, Reader},
        follow::{Front, Watch},
        window,
    },
    GhostWindow,
};
use countlet_core::{
    gaps::{fit, height_in, Bar, Need, Spot},
    geometry::{keep_visible, Anchor, Rect},
    settings::{Place, SnapSettings},
};
use slint::{ComponentHandle, PhysicalPosition, Timer, TimerMode};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    time::{Duration, Instant},
};
use windows::Win32::Foundation::HWND;

/// Heights of the widget.
const FLOATING: f32 = 44.0;
const IN_TITLE_BAR: f32 = 27.0;
const IN_TASKBAR: f32 = 32.0;
/// Kept free beside the widget.
const MARGIN: f32 = 8.0;
/// Quick switching passes many windows. The widget moves only once it has ended.
const SETTLE: Duration = Duration::from_millis(200);
/// A new window needs a moment until it has drawn its title bar.
const TRY_AGAIN: Duration = Duration::from_millis(400);
const TRIES: u8 = 4;
/// How often a bar is checked for changes that Windows does not report, such as a new tab.
const CHECK: Duration = Duration::from_secs(3);
const SLIDE: Duration = Duration::from_millis(200);
/// Half of the way between two bars. Matches `gone` in `widget.slint`.
const HOP: Duration = Duration::from_millis(170);
/// How far below the top of a window its title bar can be aimed at.
const AIM: f32 = 48.0;

#[derive(Debug, Clone, PartialEq)]
struct Sitting {
    /// Zero once it is gone.
    window: isize,
    taskbar: bool,
    app: String,
    bar: Bar,
    /// From the right end of the bar to the right edge of the widget.
    off: i32,
    disc: bool,
    /// Compared with the floating widget.
    size: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Why {
    /// The user switched to this window, for the nth try.
    Switch(u8),
    Check,
    Drag,
}

#[derive(Clone, Copy)]
struct Slide {
    from: (i32, i32),
    start: Instant,
}

#[derive(Default)]
pub struct Snap {
    seat: RefCell<Option<Sitting>>,
    /// The window it sat in before a full-screen app came.
    left: Cell<isize>,
    /// The window in front that has no room for the widget, which therefore floats.
    no_room: Cell<isize>,
    /// The last place where the user let it float.
    floating: Cell<((i32, i32), Anchor)>,
    asked: Cell<Option<(u64, Why)>>,
    reader: RefCell<Reader>,
    front: RefCell<Option<Front>>,
    watch: RefCell<Option<Watch>>,
    settle: Timer,
    check: Timer,
    hopping: Cell<bool>,
    hop_end: Timer,
    /// Where to appear again, unless that is its bar or its floating place.
    hop_to: Cell<Option<Rect>>,
    /// Full screen has ended, and it waits far away from where it belongs.
    astray: Cell<bool>,
    slide: Cell<Option<Slide>>,
    frames: Timer,
    /// What is known about the bars under the current drag. Nothing yet means that it was asked.
    seen: RefCell<HashMap<isize, Option<(String, Bar)>>>,
    target: RefCell<Option<Sitting>>,
    ghost: RefCell<Option<GhostWindow>>,
}

fn hwnd(id: isize) -> HWND {
    HWND(id as *mut _)
}

/// Keeps the current spot as long as it is free, so the widget does not jump around.
/// Leaves it only when a pill has to shrink, or can be a pill again.
fn choose(free: &[(i32, i32)], need: Need, now: Option<Spot>, wanted: Option<i32>) -> Option<Spot> {
    let best = fit(free, need, wanted)?;
    let Some(now) = now else { return Some(best) };
    let stays = fit(free, need, Some(now.right)) == Some(now);
    let could_grow = now.disc && !best.disc;
    Some(if stays && !could_grow { now } else { best })
}

impl Snap {
    /// 1 while floating.
    pub fn size(&self) -> f32 {
        match self.seat.borrow().as_ref() {
            Some(s) => s.size,
            None => 1.0,
        }
    }

    pub fn is_seated(&self) -> bool {
        self.seat.borrow().is_some()
    }

    /// It sits in a gap that is too narrow for the pill.
    pub fn must_be_disc(&self) -> bool {
        self.seat.borrow().as_ref().is_some_and(|s| s.disc)
    }

    /// Whether the bar it sits in is dark.
    pub fn dark_bar(&self) -> Option<bool> {
        self.seat.borrow().as_ref().map(|s| s.bar.dark)
    }

    pub fn floating(&self) -> ((i32, i32), Anchor) {
        self.floating.get()
    }

    pub fn is_hopping(&self) -> bool {
        self.hopping.get()
    }

    /// Where the window is right now on its way to `end`.
    pub fn on_the_way(&self, end: (i32, i32)) -> (i32, i32) {
        let Some(s) = self.slide.get() else { return end };
        let left = 1.0 - (s.start.elapsed().as_secs_f32() / SLIDE.as_secs_f32()).min(1.0);
        let k = left * left * left;
        let mix = |from: i32, to: i32| to + ((from - to) as f32 * k).round() as i32;
        (mix(s.from.0, end.0), mix(s.from.1, end.1))
    }
}

impl App {
    fn snap_settings<T>(&self, f: impl FnOnce(&SnapSettings) -> T) -> T {
        f(&self.settings().borrow().snap)
    }

    fn place_now(&self) -> Place {
        self.snap_settings(|s| s.place)
    }

    fn set_place(&self, p: Place) {
        self.settings().borrow_mut().snap.place = p;
    }

    /// The widget's window exists now.
    pub fn start_snap(&self) {
        self.sync_snap();
        self.seek(0);
    }

    /// Runs only what the settings need.
    pub fn sync_snap(&self) {
        let (follows, looks) = {
            let s = self.settings().borrow();
            (s.snap.follow && s.snap.place == Place::TitleBar, s.snap.place != Place::Free)
        };
        let front = follows || self.place_now() == Place::Taskbar || self.away_needs_front();
        {
            let mut f = self.snap.front.borrow_mut();
            if front && f.is_none() {
                *f = Front::new();
            } else if !front {
                *f = None;
            }
        }
        if !looks {
            self.snap.check.stop();
            self.snap.settle.stop();
            self.snap.reader.borrow_mut().stop();
        } else if !self.snap.check.running() {
            let f = self.link(|a, ()| a.check_bar());
            self.snap.check.start(TimerMode::Repeated, CHECK, move || f(()));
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
            window::screen_at((b.x + b.w / 2, b.y + b.h / 2)).map(|s| s.all)
        };
        let wanted = self.snap_settings(|s| s.taskbar_at).and_then(window::screen_at).map(|s| s.all);
        let on: Vec<_> = all.iter().map(|h| screen_of(*h)).collect();
        all.get(same_screen(&on, wanted)).copied()
    }

    fn ask_bar(&self, window: isize, why: Why, unless_same: bool) {
        let cover = self.handle().and_then(window::bounds).filter(|_| unless_same);
        let ticket = self.snap.reader.borrow_mut().ask(window, cover);
        self.snap.asked.set(Some((ticket, why)));
    }

    // ---- What Windows tells ----

    pub fn front_changed(&self) {
        self.away_front_changed();
        if self.is_dragging() {
            return;
        }
        match self.place_now() {
            Place::Taskbar => {
                self.stay_above_taskbar();
                self.settle_then(SETTLE, |a| a.stay_above_taskbar());
            }
            Place::TitleBar if self.snap_settings(|s| s.follow) => self.settle_then(SETTLE, App::look_at_front),
            _ => {}
        }
    }

    fn settle_then(&self, wait: Duration, then: impl Fn(&App) + 'static) {
        let f = self.link(move |a, ()| then(a));
        self.snap.settle.start(TimerMode::SingleShot, wait, move || f(()));
    }

    fn look_at_front(&self) {
        let h = window::front_window();
        let id = h.0 as isize;
        if self.is_dragging() || self.place_now() != Place::TitleBar || self.full_screen_here() || !bars::is_suitable(h) {
            return;
        }
        if self.snap.seat.borrow().as_ref().is_some_and(|s| s.window == id) {
            return;
        }
        self.ask_bar(id, Why::Switch(0), false);
    }

    fn stay_above_taskbar(&self) {
        let below = self.snap.seat.borrow().as_ref().filter(|s| s.taskbar).map(|s| hwnd(s.window));
        if let (Some(bar), Some(own)) = (below, self.handle()) {
            if bars::is_behind(own, bar) {
                window::raise(own);
            }
        }
    }

    pub fn window_moved(&self, id: isize) {
        Watch::handled();
        let Some((taskbar, width)) =
            self.snap.seat.borrow().as_ref().filter(|s| s.window == id).map(|s| (s.taskbar, s.bar.width))
        else {
            return;
        };
        let Some(f) = self.frame_of(id, taskbar) else {
            // Too narrow now, or really gone.
            let open = window::is_open(hwnd(id)) && !bars::is_cloaked(hwnd(id));
            return if open { self.let_go(id) } else { self.window_gone(id) };
        };
        if taskbar {
            self.show_or_hide();
        }
        self.follow_seat();
        if f.w != width {
            // Its buttons and tabs may be elsewhere now.
            self.settle_then(SETTLE, move |a| a.ask_bar(id, Why::Switch(0), false));
        }
    }

    pub fn window_gone(&self, id: isize) {
        let taskbar = match self.snap.seat.borrow_mut().as_mut().filter(|s| s.window == id) {
            Some(s) => {
                s.window = 0;
                s.taskbar
            }
            None => return,
        };
        self.snap.watch.take();
        // For the taskbar, the check looks for the new one once Explorer runs again.
        let next = if taskbar { None } else { bars::top_window().filter(|h| h.0 as isize != id) };
        match next {
            Some(h) if !self.is_dragging() => self.ask_bar(h.0 as isize, Why::Switch(0), false),
            _ => self.float_again(),
        }
    }

    /// Whether the taskbar that holds the widget has slid out of view.
    pub fn is_tucked(&self) -> bool {
        let seat = self.snap.seat.borrow();
        seat.as_ref().filter(|s| s.taskbar).and_then(|s| window::bounds(hwnd(s.window))).is_some_and(bars::is_tucked)
    }

    /// Looks for changes that Windows does not report.
    fn check_bar(&self) {
        if self.is_dragging() || self.snap.hopping.get() || self.full_screen_here() {
            return;
        }
        let seat = self.snap.seat.borrow().as_ref().map(|s| s.window);
        match (seat, self.place_now()) {
            (_, Place::Free) => {}
            (Some(0), _) => self.float_again(),
            (Some(id), _) => {
                self.stay_above_taskbar();
                // Windows does not tell when the window in front becomes large enough.
                if self.snap_settings(|s| s.follow) {
                    let before = self.snap.asked.get().map(|a| a.0);
                    self.look_at_front();
                    if self.snap.asked.get().map(|a| a.0) != before {
                        return;
                    }
                }
                self.ask_bar(id, Why::Check, true);
            }
            (None, Place::Taskbar) => self.seek(TRIES),
            (None, Place::TitleBar) => {
                let h = window::front_window();
                if !bars::is_suitable(h) {
                    return;
                }
                let known = h.0 as isize == self.snap.no_room.get();
                self.ask_bar(h.0 as isize, if known { Why::Check } else { Why::Switch(TRIES) }, known);
            }
        }
    }

    pub fn bar_found(&self, found: Found) {
        let snap = &self.snap;
        snap.reader.borrow_mut().answered(found.ticket);
        let Some((_, why)) = snap.asked.get().filter(|(t, _)| *t == found.ticket) else { return };
        snap.asked.set(None);
        if why == Why::Drag {
            let bar = if let Look::Bar(b) = found.bar { Some((found.app, b)) } else { None };
            snap.seen.borrow_mut().insert(found.window, bar);
            if self.is_dragging() {
                self.aim();
            }
            return;
        }
        if self.is_dragging() || self.place_now() == Place::Free || self.full_screen_here() {
            return;
        }
        match (found.bar, why) {
            (Look::Same, _) => {}
            (Look::Bar(bar), _) => self.sit_if_room(found.window, found.app, bar),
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

    fn size_in(&self, bar: &Bar, taskbar: bool) -> f32 {
        height_in(bar.height as f32 / self.scale(), if taskbar { IN_TASKBAR } else { IN_TITLE_BAR }) / FLOATING
    }

    fn need(&self, k: f32) -> Need {
        Need {
            pill: self.px(self.pill_width() * k),
            disc: self.px(44.0 * k),
            margin: self.px(MARGIN),
            only_disc: self.wants_disc(),
        }
    }

    fn sit_if_room(&self, window: isize, app: String, bar: Bar) {
        let taskbar = bars::is_taskbar(hwnd(window));
        let now = {
            let seat = self.snap.seat.borrow();
            seat.as_ref().filter(|s| s.window == window).map(|s| Spot { right: bar.width - s.off, disc: s.disc })
        };
        let wanted = self.snap_settings(|s| s.spot(&app)).map(|off| bar.width - off);
        let size = self.size_in(&bar, taskbar);
        match choose(&bar.free, self.need(size), now, wanted) {
            Some(spot) => {
                let off = bar.width - spot.right;
                self.sit(Sitting { window, taskbar, app, bar, off, disc: spot.disc, size });
            }
            None => self.let_go(window),
        }
    }

    /// Another width may need another spot.
    pub fn refit(&self) {
        let seat = self.snap.seat.borrow().clone();
        if let Some(s) = seat.filter(|s| s.window != 0) {
            self.sit_if_room(s.window, s.app, s.bar);
        }
    }

    fn sit(&self, new: Sitting) {
        let snap = &self.snap;
        let old = snap.seat.replace(Some(new.clone()));
        snap.no_room.set(0);
        if old.as_ref().map(|o| o.window) != Some(new.window) {
            snap.watch.take();
            snap.watch.replace(Some(Watch::new(new.window)));
        }
        if new.taskbar {
            if let Some(h) = self.handle() {
                window::raise(h);
            }
        }
        let Some(end) = self.seat_rect() else { return self.window_gone(new.window) };
        let same_bar = old.as_ref().is_some_and(|o| o.window == new.window);
        let astray = snap.astray.replace(false);
        let here = old.is_some() && right_middle(end) == right_middle(self.shape());
        if (old.is_none() && !astray) || same_bar || here || snap.hopping.get() {
            if snap.hopping.get() {
                // It is on its way and will arrive at this one.
                return;
            }
            self.move_there(end, Anchor::Right, !here);
        } else {
            self.hop();
        }
        self.sync_snap();
        self.show_or_hide();
    }

    /// No room: stays at the same spot of the screen and floats there.
    fn let_go(&self, window: isize) {
        self.snap.no_room.set(window);
        if self.snap.seat.take().is_none() {
            if self.snap.astray.replace(false) {
                self.hop();
            }
            return;
        }
        self.snap.watch.take();
        let end = keep_visible(self.around(self.shape()), &window::work_areas());
        self.move_there(end, self.edge_for(end), true);
        self.show_or_hide();
    }

    /// Goes back to where it floated last.
    fn float_again(&self) {
        if self.snap.seat.take().is_some() {
            self.snap.watch.take();
            self.snap.no_room.set(0);
            self.hop();
            self.show_or_hide();
        }
    }

    /// Today's size around the right end and the middle of `r`.
    fn around(&self, r: Rect) -> Rect {
        let (right, middle) = right_middle(r);
        let (w, h) = self.shape_size();
        Rect::new(right - w, middle - h / 2, w, h)
    }

    /// Up and out, then down and in at the new place.
    fn hop(&self) {
        let snap = &self.snap;
        if !window::animations() {
            return self.arrive();
        }
        snap.slide.set(None);
        snap.hopping.set(true);
        self.show_away(true);
        let f = self.link(|a, ()| {
            a.snap.hopping.set(false);
            a.arrive();
            a.show_away(false);
        });
        snap.hop_end.start(TimerMode::SingleShot, HOP, move || f(()));
    }

    /// Appears at a floating place.
    pub fn hop_to(&self, r: Rect) {
        self.snap.hop_to.set(Some(r));
        self.hop();
    }

    /// A full-screen app covers its bar.
    pub fn leave_seat(&self) {
        self.snap.settle.stop();
        self.snap.watch.take();
        if let Some(s) = self.snap.seat.take() {
            self.snap.left.set(s.window);
        }
    }

    /// Full screen is over.
    pub fn return_to_place(&self) {
        self.snap.astray.set(true);
        let left = Some(hwnd(self.snap.left.take())).filter(|h| bars::is_suitable(*h));
        let found = match self.place_now() {
            Place::Free => None,
            Place::Taskbar => self.own_taskbar(),
            Place::TitleBar if left.is_some() && !self.snap_settings(|s| s.follow) => left,
            Place::TitleBar => {
                let front = window::front_window();
                if bars::is_suitable(front) { Some(front) } else { bars::top_window() }
            }
        };
        match found {
            Some(h) => self.ask_bar(h.0 as isize, Why::Switch(0), false),
            None => {
                self.snap.astray.set(false);
                self.hop();
            }
        }
    }

    fn arrive(&self) {
        if let Some(r) = self.snap.hop_to.take().filter(|_| !self.snap.is_seated()) {
            return self.move_there(self.around(r), self.edge_for(r), false);
        }
        let (end, edge) = match self.seat_rect() {
            Some(r) => (r, Anchor::Right),
            None if self.snap.is_seated() => return,
            None => {
                let (at, edge) = self.snap.floating.get();
                self.show_look();
                (keep_visible(Rect::from_edge(at, self.shape_size(), edge), &window::work_areas()), edge)
            }
        };
        self.move_there(end, edge, false);
    }

    fn move_there(&self, end: Rect, edge: Anchor, slowly: bool) {
        let from = self.shape();
        self.show_look();
        self.put_shape(end, edge);
        let slide = slowly && window::animations() && right_middle(from) != right_middle(end);
        self.snap.slide.set(slide.then(|| {
            let (right, middle) = right_middle(from);
            let same_edge = match edge {
                Anchor::Right => Rect::new(right - end.w, middle - end.h / 2, end.w, end.h),
                Anchor::Left => Rect::new(from.x, middle - end.h / 2, end.w, end.h),
            };
            Slide { from: self.window_spot(same_edge), start: Instant::now() }
        }));
        self.place();
        if slide {
            let f = self.link(|a, ()| {
                a.place();
                if a.snap.slide.get().is_none_or(|s| s.start.elapsed() >= SLIDE) {
                    a.snap.slide.set(None);
                    a.snap.frames.stop();
                    a.place();
                }
            });
            self.snap.frames.start(TimerMode::Repeated, Duration::from_millis(8), move || f(()));
        }
    }

    fn frame_of(&self, id: isize, taskbar: bool) -> Option<Rect> {
        let h = hwnd(id);
        if taskbar {
            window::bounds(h)
        } else {
            window::frame(h).filter(|_| bars::is_suitable(h))
        }
    }

    fn rect_of(&self, s: &Sitting) -> Option<Rect> {
        let f = self.frame_of(s.window, s.taskbar)?;
        let (w, h) = self.size_at(s.size, s.disc || self.wants_disc(), true);
        Some(Rect::new(f.x + f.w - s.off - w, f.y + s.bar.top + s.bar.height / 2 - h / 2, w, h))
    }

    /// The widget's place in its bar at its size right now.
    pub fn seat_rect(&self) -> Option<Rect> {
        let r = self.rect_of(self.snap.seat.borrow().as_ref()?)?;
        let (w, h) = self.shape_size();
        Some(Rect::new(r.x + r.w - w, r.y + r.h / 2 - h / 2, w, h))
    }

    /// Goes where its window went.
    pub fn follow_seat(&self) {
        if let Some(r) = self.seat_rect().filter(|_| !self.snap.hopping.get()) {
            self.put_shape(r, Anchor::Right);
            self.place();
        }
    }

    // ---- Dragging ----

    /// The widget is picked up. It floats as long as it is held.
    pub fn lift(&self) {
        let snap = &self.snap;
        snap.settle.stop();
        snap.slide.set(None);
        snap.asked.set(None);
        snap.seen.borrow_mut().clear();
        snap.watch.take();
        if snap.hopping.replace(false) {
            snap.hop_end.stop();
            self.show_away(false);
        }
        snap.seat.take();
        snap.left.set(0);
        snap.hop_to.set(None);
        snap.astray.set(false);
        self.show_look();
    }

    /// Shows where the widget would land.
    pub fn aim(&self) {
        let target = self.aimed_at();
        let spot = target.as_ref().and_then(|t| self.rect_of(t));
        self.snap.target.replace(target.filter(|_| spot.is_some()));
        match spot {
            Some(r) => self.show_ghost(r),
            None => self.hide_ghost(),
        }
    }

    fn aimed_at(&self) -> Option<Sitting> {
        let mouse = window::cursor();
        let r = self.shape();
        let (title_bar, in_taskbar) = self.snap_settings(|s| (s.title_bar, s.taskbar));
        let under = |h: &HWND| in_taskbar && window::bounds(*h).is_some_and(|b| b.contains(mouse, 0));
        let taskbar = bars::taskbars().into_iter().find(under);
        let h = taskbar.or_else(|| {
            let (right, middle) = right_middle(r);
            let h = bars::window_at((right - r.w / 2, middle)).filter(|_| title_bar)?;
            let f = window::frame(h)?;
            let top = f.y.max(window::screen_at((f.x + f.w / 2, f.y + f.h / 2)).map_or(f.y, |s| s.all.y));
            (middle - top < self.px(AIM)).then_some(h)
        })?;
        let id = h.0 as isize;
        let known = self.snap.seen.borrow().get(&id).cloned();
        let Some(known) = known else {
            self.snap.seen.borrow_mut().insert(id, None);
            self.ask_bar(id, Why::Drag, false);
            return None;
        };
        let (app, bar) = known?;
        let f = if taskbar.is_some() { window::bounds(h) } else { window::frame(h) }?;
        let size = self.size_in(&bar, taskbar.is_some());
        let spot = fit(&bar.free, self.need(size), Some(right_middle(r).0 - f.x))?;
        let off = bar.width - spot.right;
        Some(Sitting { window: id, taskbar: taskbar.is_some(), app, off, bar, disc: spot.disc, size })
    }

    /// The widget was let go. Gives whether it sits in a bar now.
    pub fn drop_in_bar(&self) -> bool {
        self.hide_ghost();
        self.snap.seen.borrow_mut().clear();
        let target = self.snap.target.take();
        let place = match &target {
            None => Place::Free,
            Some(t) if t.taskbar => Place::Taskbar,
            Some(_) => Place::TitleBar,
        };
        self.set_place(place);
        self.sync_snap();
        let Some(t) = target else { return false };
        let at = self.rect_of(&t).filter(|_| t.taskbar).map(right_middle);
        {
            let snap = &mut self.settings().borrow_mut().snap;
            snap.remember(&t.app, t.off);
            snap.taskbar_at = at.or(snap.taskbar_at);
        }
        self.sit(t);
        true
    }

    fn show_ghost(&self, r: Rect) {
        let made = self.snap.ghost.borrow().is_some();
        if !made {
            let Ok(g) = window::quietly(GhostWindow::new) else { return };
            self.snap.ghost.replace(Some(g));
        }
        let ghost = self.snap.ghost.borrow();
        let Some(g) = ghost.as_ref() else { return };
        let scale = g.window().scale_factor();
        g.set_across(r.w as f32 / scale);
        g.set_high(r.h as f32 / scale);
        g.window().set_position(PhysicalPosition::new(r.x, r.y));
        if made || g.show().is_err() {
            return;
        }
        let weak = g.as_weak();
        let _ = slint::spawn_local(async move {
            use slint::winit_030::WinitWindowAccessor;
            let Some(g) = weak.upgrade() else { return };
            if g.window().winit_window().await.is_ok() {
                if let Some(h) = window::handle(g.window()) {
                    window::make_floating(h, true);
                }
            }
        });
    }

    fn hide_ghost(&self) {
        if let Some(g) = self.snap.ghost.take() {
            let _ = g.hide();
        }
    }

    // ---- What the user chooses ----

    /// Remembers where it floats, for the time when no bar has room.
    pub fn remember_floating(&self, spot: (i32, i32), edge: Anchor) {
        self.snap.floating.set((spot, edge));
    }

    pub fn set_snap_title_bar(&self, on: bool) {
        self.settings().borrow_mut().snap.title_bar = on;
        match (on, self.place_now()) {
            (true, Place::Free) => {
                self.set_place(Place::TitleBar);
                self.sync_snap();
                self.seek(0);
            }
            (false, Place::TitleBar) => {
                self.set_place(Place::Free);
                self.sync_snap();
                self.float_again();
            }
            _ => {}
        }
        self.changed();
    }

    pub fn set_follow(&self, on: bool) {
        self.settings().borrow_mut().snap.follow = on;
        self.sync_snap();
        if on {
            // While Countlet's own window is in front, the one behind it counts.
            if window::ours_in_front() && self.place_now() == Place::TitleBar {
                self.seek(0);
            } else {
                self.look_at_front();
            }
        }
        self.changed();
    }

    /// The shortcut.
    pub fn toggle_follow(&self) {
        let (on, possible) = self.snap_settings(|s| (!s.follow, s.title_bar));
        if !possible {
            return self.show_message("Turn on Snap to title bar first");
        }
        self.set_follow(on);
        self.show_message(if on { "Following the active window" } else { "No longer following" });
    }

    pub fn set_snap_taskbar(&self, on: bool) {
        self.settings().borrow_mut().snap.taskbar = on;
        if !on && self.place_now() == Place::Taskbar {
            self.set_place(Place::Free);
            // Just above the taskbar.
            self.let_go(0);
            let edge = self.anchor();
            self.remember_floating(self.shape().fixed_edge(edge), edge);
            self.sync_snap();
        }
        self.changed();
    }
}

/// Which of these is on the wanted screen. The first one if none is.
fn same_screen(on: &[Option<Rect>], wanted: Option<Rect>) -> usize {
    on.iter().position(|s| s.is_some() && *s == wanted).unwrap_or(0)
}

fn right_middle(r: Rect) -> (i32, i32) {
    (r.x + r.w, r.y + r.h / 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEED: Need = Need { pill: 100, disc: 34, margin: 10, only_disc: false };

    fn at(right: i32, disc: bool) -> Option<Spot> {
        Some(Spot { right, disc })
    }

    #[test]
    fn the_chosen_taskbar_is_found_again() {
        let screens = [Some(Rect::new(0, 0, 1920, 1080)), None, Some(Rect::new(1920, 0, 1920, 1080))];
        assert_eq!(same_screen(&screens, screens[2]), 2);
        assert_eq!(same_screen(&screens, Some(Rect::new(-800, 0, 800, 600))), 0, "that screen is gone");
        assert_eq!(same_screen(&screens, None), 0);
        assert_eq!(same_screen(&[], screens[0]), 0);
    }

    #[test]
    fn a_spot_is_kept_while_it_is_free() {
        let free = [(0, 300), (400, 900)];
        assert_eq!(choose(&free, NEED, None, None), at(890, false));
        assert_eq!(choose(&free, NEED, at(200, false), None), at(200, false), "more room elsewhere is no reason to move");
        assert_eq!(choose(&free, NEED, at(350, false), None), at(890, false), "something is there now");
        assert_eq!(choose(&free, NEED, at(350, false), Some(250)), at(250, false));
        assert_eq!(choose(&[], NEED, at(200, false), None), None);
    }

    #[test]
    fn a_disc_becomes_a_pill_again_when_there_is_room() {
        assert_eq!(choose(&[(0, 60)], NEED, at(200, false), None), at(50, true));
        assert_eq!(choose(&[(0, 60)], NEED, at(50, true), None), at(50, true));
        assert_eq!(choose(&[(0, 60), (100, 400)], NEED, at(50, true), None), at(390, false));
        // The user's own disc stays where it is.
        let disc = Need { only_disc: true, ..NEED };
        assert_eq!(choose(&[(0, 60), (100, 400)], disc, at(50, true), None), at(50, true));
    }

    #[test]
    fn a_slide_starts_at_the_old_place_and_ends_at_the_new_one() {
        let s = Snap::default();
        assert_eq!(s.on_the_way((5, 6)), (5, 6));
        s.slide.set(Some(Slide { from: (1000, -50), start: Instant::now() }));
        let (x, y) = s.on_the_way((0, 0));
        assert!((900..=1000).contains(&x) && (-50..=-45).contains(&y), "{x} {y}");
        s.slide.set(Instant::now().checked_sub(SLIDE).map(|start| Slide { from: (1000, -50), start }));
        assert_eq!(s.on_the_way((0, 0)), (0, 0));
    }
}
