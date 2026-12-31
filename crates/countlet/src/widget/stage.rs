//! How the widget looks, how large it is and where it is.

use super::{ring::{design_of, drawn, inks_of}, seat::{frame_of, Seat, Sitting}, sight::Sight};
use crate::{
    parts::{
        body::Body,
        grip::Grip,
        message::{Message, Said, Speaker},
        saved::Saved,
        views::Views,
    },
    signal::{Me, Signal},
    timing::Timing,
    win::{bars, clock, dialog, theme, screens, shell, steady::Steady, window},
    IconKind, LevelNote, RingDesign, RingInks,
};
use countlet_core::{
    alerts::Alert,
    engine::{Mode, State},
    geometry::{self, Anchor, Rect},
    settings::{Ground, Settings, Shape, SnappedLook, WhenFull},
};
use slint::{Timer, TimerMode};
use std::{cell::Cell, rc::Rc, time::Duration};

/// How soon it tries again to join the taskbar, or to leave it.
const TRY_AGAIN: Duration = Duration::from_millis(300);
/// Out of the settings it appears once it has reached the app in use.
const ARRIVED: Duration = Duration::from_millis(600);

/// Whether the one TickLet is seen in the settings window instead of its own.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Inside {
    #[default]
    No,
    Yes,
    /// It has left, and its own window is not to be seen yet.
    Leaving,
}

/// While it is in the hand over a bar, it is seen at the place there that is nearest to the mouse.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pin {
    /// Its right edge and its middle.
    pub at: (i32, i32),
    pub size: f32,
    pub disc: bool,
    /// The window, and the free part of its bar.
    pub part: (isize, Option<(i32, i32)>),
}

pub struct Stage {
    me: Me<Stage>,
    pub body: Rc<Body>,
    pub saved: Rc<Saved>,
    pub timing: Rc<Timing>,
    pub seat: Seat,
    pub sight: Sight,
    pub grip: Grip,
    pub pin: Cell<Option<Pin>>,
    pub hovered: Cell<bool>,
    views: Rc<Views>,
    hidden: Cell<bool>,
    /// It is turned off, see `is_off`.
    off: Cell<bool>,
    inside: Cell<Inside>,
    /// Where it is in the settings: in hundredths of their title bar, or else below that.
    face_seat: Cell<Option<u8>>,
    arrives: Timer,
    /// The user puts it into a title bar by hand now, so a click on it does nothing.
    pub placing: Cell<bool>,
    /// A message grows out of it now, and both are one piece.
    speaks: Cell<bool>,
    /// Where its message lies, with TickLet if they are one piece.
    message_at: Cell<Option<Rect>>,
    message: Rc<Message>,
    join: Timer,
    steady: Steady,
    /// The widget has just been hidden, so the mouse is not on it any more.
    pub concealed: Signal,
    /// A click with the other mouse button.
    pub asked: Signal,
    /// It was turned off, or on again.
    pub turned: Signal,
}

/// The right edge and the middle, which stay in place while the size changes.
pub fn right_middle(r: Rect) -> (i32, i32) {
    (r.x + r.w, r.y + r.h / 2)
}

/// Matches `Ground.dark` in `theme.slint`.
fn is_dim(c: slint::Color) -> bool {
    f32::from(c.red()) * 0.299 + f32::from(c.green()) * 0.587 + f32::from(c.blue()) * 0.114 < 140.0
}

impl Stage {
    pub fn new(body: Rc<Body>, saved: Rc<Saved>, timing: Rc<Timing>, views: Rc<Views>) -> Rc<Self> {
        Rc::new_cyclic(|me| Stage {
            me: Me::new(me),
            body,
            saved,
            timing,
            seat: Seat::default(),
            sight: Sight::default(),
            grip: Grip::default(),
            pin: Cell::default(),
            hovered: Cell::new(false),
            views,
            hidden: Cell::new(false),
            off: Cell::default(),
            inside: Cell::default(),
            face_seat: Cell::default(),
            arrives: Timer::default(),
            placing: Cell::default(),
            speaks: Cell::default(),
            message_at: Cell::default(),
            message: Rc::default(),
            join: Timer::default(),
            steady: Steady::default(),
            concealed: Signal::default(),
            asked: Signal::default(),
            turned: Signal::default(),
        })
    }

    // ---- The look ----

    /// How the widget looks at the place where it is now.
    pub fn show_look(&self) {
        // On its way to another bar it keeps its look until it is out of sight.
        if self.seat.hopping.get() {
            return;
        }
        let (ui, noticed) = (&self.body.ui, self.is_noticed());
        let quiet = self.seat.is_snapped() && !noticed;
        ui.set_size(self.size());
        ui.set_largest(self.floating_size());
        ui.set_minimal(self.saved.settings().borrow().snapped_look == SnappedLook::Minimal);
        ui.set_quiet(quiet);
        ui.set_disc(self.is_disc());
        // In a bar it has no ground of its own, so it lies on that of its message.
        let below = if self.speaks.get() { Some(is_dim(self.ground())) } else { self.seat.dark_bar().filter(|_| quiet) };
        ui.set_dark(below.unwrap_or_else(|| self.is_dark()));
        ui.set_ground(self.ground());
        let ring = self.ring();
        ui.set_design(ring.0);
        ui.set_inks(ring.1);
        ui.set_speaks(self.speaks.get());
        ui.set_faint(!noticed && !self.speaks.get() && self.sight.is_faint());
        ui.set_still(self.sight.is_full());
        let seen = !self.is_off() && !self.hidden.get() && !self.sight.is_full() && !self.sight.is_faint();
        ui.set_breathes(seen && shell::animations());
    }

    pub fn speak(&self, on: bool) {
        if self.speaks.replace(on) != on {
            self.show_look();
        }
    }

    /// What is said in a few words makes room for it.
    pub fn set_message_at(&self, at: Option<Rect>) {
        if self.message_at.replace(at) != at {
            if let Some(at) = at {
                self.message.make_way(at, self.with_message(self.seen_at()), self.body.scale());
            }
        }
    }

    /// `beside`, and the message of TickLet if it lies there.
    fn with_message(&self, beside: Rect) -> Rect {
        self.message_at.get().filter(|_| beside == self.seen_at()).map_or(beside, |m| beside.with(m))
    }

    /// It is on its way to another place.
    pub fn is_on_the_way(&self) -> bool {
        self.seat.hopping.get() || self.seat.slide.get().is_some_and(|s| !s.is_over())
    }

    pub fn is_dark(&self) -> bool {
        theme::is_dark(self.saved.settings().borrow().theme)
    }

    /// What TickLet and its messages lie on.
    pub fn ground(&self) -> slint::Color {
        drawn(self.saved.settings().borrow().ground.colour(self.is_dark()))
    }

    /// How its ring is drawn, and in which colours.
    pub fn ring(&self) -> (RingDesign, RingInks) {
        let ring = self.saved.settings().borrow().ring;
        (design_of(ring.design), ring.stages.map_or_else(RingInks::default, inks_of))
    }

    pub fn choose_ground(&self, ground: Ground) {
        self.saved.settings().borrow_mut().ground = ground;
        self.show_look();
        self.saved.changed();
    }

    /// It is used, or has something to say.
    fn is_noticed(&self) -> bool {
        let v = self.timing.view();
        self.hovered.get() || self.grip.is_moving() || v.state == State::TimeUp || v.alerting
    }

    pub fn is_disc(&self) -> bool {
        self.wants_disc() || self.seat.must_be_disc() || self.pin.get().is_some_and(|p| p.disc)
    }

    pub fn wants_disc(&self) -> bool {
        self.saved.settings().borrow().shape == Shape::Disc
    }

    /// The same widget in the settings window.
    pub fn show_face(&self) {
        let ui = &self.body.ui;
        self.views.each(|l| {
            l.set_digits(ui.get_digits());
            l.set_time_width(ui.get_time_width());
            l.set_unit(ui.get_unit());
            l.set_low(ui.get_low());
            l.set_alerting(ui.get_alerting());
            l.set_final_text(ui.get_final_text());
        });
    }

    /// Shakes it and says why something cannot be done.
    pub fn refuse(&self, text: &str) {
        self.body.ui.invoke_nudge();
        self.views.each(|l| l.set_nudges(l.get_nudges().wrapping_add(1)));
        self.show_message(Said::Text(text), if self.is_hidden() { self.where_to_speak() } else { self.seen_at() });
    }

    /// Shows for a moment what was just done.
    pub fn act(&self, icon: IconKind) {
        self.body.ui.invoke_act(icon);
        self.views.each(|l| {
            l.set_acted(icon);
            l.set_acts(l.get_acts().wrapping_add(1));
        });
    }

    // ---- In a bar or not ----

    /// Gives where it sat before.
    pub fn sit(&self, new: Sitting) -> Option<Sitting> {
        let old = self.seat.put(new);
        self.join_taskbar();
        old
    }

    /// Gives where it sat.
    pub fn get_up(&self) -> Option<Sitting> {
        let old = self.seat.take();
        self.join_taskbar();
        old
    }

    /// It belongs to the taskbar only while it sits there.
    pub fn join_taskbar(&self) {
        let Some(h) = self.body.handle() else { return };
        self.steady.sits(h, self.seat.taskbar());
        if window::belong_to(h, self.seat.taskbar()) {
            self.join.stop();
        } else {
            self.join.start(TimerMode::SingleShot, TRY_AGAIN, self.me.call(Stage::join_taskbar));
        }
    }

    // ---- In the settings window ----

    pub fn is_inside(&self) -> bool {
        self.inside.get() == Inside::Yes
    }

    pub fn face_seat(&self) -> Option<u8> {
        self.face_seat.get()
    }

    /// From now on it is seen in the settings. Its own window stays at its place, out of sight.
    pub fn go_inside(&self, seat: Option<u8>) {
        self.arrives.stop();
        self.hush();
        self.inside.set(Inside::Yes);
        self.face_seat.set(seat);
        self.show_or_hide();
        self.show_inside();
    }

    /// Back to its own window, at once or after its way to another app.
    pub fn come_out(&self, travels: bool) {
        if !self.is_inside() {
            return;
        }
        self.inside.set(Inside::Leaving);
        self.show_inside();
        if travels {
            self.arrives.start(TimerMode::SingleShot, ARRIVED, self.me.call(Stage::arrive));
        } else {
            self.arrive();
        }
    }

    /// Its way to the app in use is over, so there is nothing more to wait for.
    pub fn has_arrived(&self) {
        if self.inside.get() == Inside::Leaving {
            self.arrive();
        }
    }

    fn arrive(&self) {
        self.arrives.stop();
        self.inside.set(Inside::No);
        self.show_or_hide();
    }

    /// The user has moved it within the settings.
    pub fn seat_face(&self, seat: Option<u8>) {
        self.face_seat.set(seat);
        if seat.is_some() {
            self.saved.set(|s| s.seat_in_settings = seat);
        }
        self.show_inside();
    }

    fn show_inside(&self) {
        self.views.each(|l| {
            l.set_inside(self.is_inside());
            l.set_seat(self.face_seat.get().map_or(-1, i32::from));
        });
    }

    // ---- In sight or not ----

    /// Something fills the main screen. Also while the switch for moving away is off.
    pub fn screen_is_full(&self) -> bool {
        self.sight.is_full() || screens::screen_at((0, 0)).is_some_and(|s| bars::fills(s.all).is_some())
    }

    /// The user cannot see it anywhere, neither its own window nor in the settings.
    pub fn is_hidden(&self) -> bool {
        self.hidden.get() && (self.off.get() || !self.is_inside())
    }

    /// Its own window cannot be seen now.
    pub fn is_out_of_sight(&self) -> bool {
        self.hidden.get()
    }

    /// Where the user sees it.
    pub fn seen_at(&self) -> Rect {
        let settings = self.views.settings_in_view().filter(|_| self.is_inside()).and_then(window::frame);
        settings.map_or(self.body.shape(), |f| {
            let [x, y, w, h] = dialog::face().map(|v| self.body.px(v as f32));
            Rect::new(f.x + x, f.y + y, w, h)
        })
    }

    /// The user does not want it on the screen at all, or CountLet is frozen.
    pub fn is_off(&self) -> bool {
        let s = self.saved.settings().borrow();
        !s.ticklet || s.is_frozen(clock::utc())
    }

    /// While it is in the settings, its own window is out of sight.
    pub fn show_or_hide(&self) {
        let off = self.is_off();
        let hide = off || self.inside.get() != Inside::No || self.seat.is_tucked() || self.is_hidden_by_full_screen();
        let Some(h) = self.body.handle() else { return };
        if self.hidden.replace(hide) != hide {
            window::conceal(h, hide);
            self.show_look();
            if hide {
                self.concealed.send(());
            }
        }
        if self.off.replace(off) != off {
            self.turned.send(());
        }
    }

    /// With Notify only, a timer is out of sight until it ends.
    fn is_hidden_by_full_screen(&self) -> bool {
        let (notifies, silent) = {
            let s = self.saved.settings().borrow();
            (s.away.full == WhenFull::Notify, s.alerts.of(Alert::TimeUp).sound.is_none())
        };
        self.sight.is_full()
            && notifies
            && self.timing.mode() == Mode::Timer
            && !self.sight.is_shown_for_a_moment()
            // Without a sound, the red alert shows that time is up.
            && !(silent && self.timing.state() == State::TimeUp)
    }

    // ---- Size and place ----

    /// As the user wants it while it floats.
    pub fn floating_size(&self) -> f32 {
        f32::from(self.saved.settings().borrow().size) / 100.0
    }

    /// Now. In a bar that decides.
    pub fn size(&self) -> f32 {
        self.seat.size().or(self.pin.get().map(|p| p.size)).unwrap_or_else(|| self.floating_size())
    }

    /// Another size for the floating TickLet, in percent. Whether that is new.
    pub fn resize(&self, percent: i32) -> bool {
        let (least, most) = (*Settings::SIZES.start(), *Settings::SIZES.end());
        let new = percent.clamp(least.into(), most.into()) as u8;
        std::mem::replace(&mut self.saved.settings().borrow_mut().size, new) != new
    }

    /// Size of the shape once any narrowing has finished.
    pub fn shape_size(&self) -> (i32, i32) {
        let quiet = self.seat.is_snapped() && !self.is_noticed();
        self.body.size_at(self.size(), self.is_disc(), quiet)
    }

    /// The same place with today's size; the fixed edge and the middle stay put.
    pub fn with_size(&self, r: Rect) -> Rect {
        let new = geometry::resize(r, self.shape_size(), self.body.anchor());
        Rect { y: r.y + r.h / 2 - new.h / 2, ..new }
    }

    /// Today's size, moved only as far as needed to stay on screen.
    pub fn fitted(&self) -> Rect {
        geometry::fit(self.body.shape(), self.shape_size(), self.body.anchor(), &screens::work_areas())
    }

    /// Today's size around the right end and the middle of `r`.
    pub fn around(&self, r: Rect) -> Rect {
        let (right, middle) = right_middle(r);
        let (w, h) = self.shape_size();
        Rect::new(right - w, middle - h / 2, w, h)
    }

    /// The saved place, or the top right of the main screen, at the size known so far.
    pub fn start_place(&self) -> Rect {
        let areas = screens::work_areas();
        let main = areas.first().copied().unwrap_or(Rect::new(0, 0, 1280, 720));
        let size = self.shape_size();
        let s = self.saved.settings().borrow();
        let wanted = match s.position {
            Some(p) => Rect::from_edge(p, size, s.fixed_edge),
            None => geometry::first_position(size, main, self.body.px(24.0)),
        };
        geometry::keep_visible(wanted, &areas)
    }

    /// Where it would sit in this bar.
    pub fn rect_of(&self, s: &Sitting) -> Option<Rect> {
        let f = frame_of(s.window, s.taskbar)?;
        let (w, h) = self.body.size_at(s.size, s.disc || self.wants_disc(), !s.loose);
        Some(Rect::new(f.x + f.w - s.off - w, f.y + s.bar.top + s.bar.height / 2 - h / 2, w, h))
    }

    /// The widget's place in its bar at its size right now.
    pub fn seat_rect(&self) -> Option<Rect> {
        self.seat.with(|s| self.rect_of(s)).flatten().map(|r| self.around(r))
    }

    /// Accepts a resting place and decides which edge stays fixed from now on.
    pub fn settle(&self, r: Rect) {
        self.put_shape(r, self.edge_for(r));
    }

    pub fn edge_for(&self, r: Rect) -> Anchor {
        geometry::nearest(r, &screens::work_areas()).map_or(Anchor::Right, |a| geometry::anchor_for(r, a))
    }

    pub fn put_shape(&self, r: Rect, edge: Anchor) {
        self.body.put(r, edge);
        self.update_outline();
    }

    pub fn update_outline(&self) {
        self.body.update_outline(self.shape_size());
    }

    /// The shape where it is seen, or would be if it were not on its way.
    pub fn shown_shape(&self) -> Rect {
        let (w, h) = self.shape_size();
        self.pin.get().map_or(self.body.shape(), |p| Rect::new(p.at.0 - w, p.at.1 - h / 2, w, h))
    }

    pub fn place(&self) {
        if self.seat.hopping.get() {
            return;
        }
        if let Some(h) = self.body.handle() {
            let (x, y) = self.seat.on_the_way(self.body.window_spot(self.shown_shape()));
            // With its size, so that a larger window and its new place come in one step.
            let (w, height) = self.body.window_size();
            window::put(h, Rect::new(x, y, w, height));
        }
    }

    /// This is where the widget floats, now and when no bar has room for it.
    pub fn keep_floating(&self) {
        let edge = self.body.anchor();
        let mut s = self.saved.settings().borrow_mut();
        s.position = Some(self.body.shape().fixed_edge(edge));
        s.fixed_edge = edge;
    }
}

impl Stage {
    pub fn settings_window(&self) -> Option<windows::Win32::Foundation::HWND> {
        self.views.settings_in_view()
    }

    pub fn settings_in_front(&self) -> bool {
        self.views.settings_in_view().is_some_and(window::in_front)
    }

    /// Where the user looks: near the bottom of the settings window while they use that, or else at the widget.
    pub fn where_to_speak(&self) -> Rect {
        let settings = self.views.settings_in_view().filter(|_| window::ours_in_front()).and_then(window::bounds);
        settings.map_or(self.body.shape(), |s| Rect::new(s.x, s.y + s.h - self.body.px(56.0), s.w, 0))
    }

    /// How TickLet finds its place in an app now. `at` is where it is going.
    pub fn say_level(&self, note: LevelNote) {
        let at = self.seat_rect().unwrap_or_else(|| self.body.shape());
        self.show_message(Said::Level(note), at);
    }

    /// It leaves the app that the message is about.
    pub fn hush(&self) {
        self.message.end_about_app();
    }

    /// The window under it has moved, and the message goes with it.
    pub fn keep_message_beside(&self) {
        self.message.stay_beside(self.with_message(self.body.shape()), self.body.scale());
    }

    fn show_message(&self, said: Said<'_>, beside: Rect) {
        // Over a film or a game nothing may pop up.
        if !self.sight.is_full() {
            self.message.show(said, self.is_dark(), self.with_message(beside), self.body.scale());
        }
    }
}

impl Speaker for Stage {
    fn say(&self, text: &str) {
        self.show_message(Said::Text(text), self.where_to_speak());
    }
}
