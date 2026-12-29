//! What the user does with the mouse on the widget, and the small icon that shows what a click would do.

use super::{away::Away, snap::Snap, stage::Stage};
use crate::{
    parts::{
        grip::{Pull, Released},
        views::Views,
    },
    signal::{Me, Signal},
    win::{bars, dialog, input, screens, shell, window},
    IconKind,
};
use countlet_core::{
    clicks::{hover_icon, no_action_message, Click, ClickAction, Column, HoverIcon},
    engine::{Action, Mode, View},
    geometry::{self, Rect},
    settings::{Shape, SnappedLook},
};
use slint::{
    winit_030::{winit::event::WindowEvent, EventResult, WinitWindowAccessor},
    ComponentHandle, Timer, TimerMode,
};
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

/// What one notch of the wheel changes: the size in percent, or the time in seconds, and with Shift less of it.
const STEP: i32 = 5;
const MINUTE: i32 = 60;
const MOMENT: i32 = 5;
/// So far a notch goes. A touchpad sends many small parts of one.
const NOTCH: f32 = 60.0;
const DRAG_START: f32 = 4.0;
const FRAME: Duration = Duration::from_millis(8);
const KEYS: Duration = Duration::from_millis(50);
/// The title bar of the settings: how high it is, and what is kept free at its ends. As in `status.slint`.
const STRIP: f32 = 40.0;
const HIGHEST: f32 = 32.0;
const ENDS: (f32, f32) = (16.0, 104.0);

pub struct Hand {
    me: Me<Hand>,
    stage: Rc<Stage>,
    snap: Rc<Snap>,
    away: Rc<Away>,
    views: Rc<Views>,
    drag_check: Timer,
    key_check: Timer,
    /// The mouse is over the working widget in the settings window or the panel.
    face_hovered: Cell<bool>,
    /// The part of a notch that the wheel has gone.
    turned: Cell<f32>,
    /// A click that opens the quick panel.
    pub wants_panel: Signal,
}

fn held_click() -> Click {
    let (ctrl, shift) = input::keys();
    Click::from_keys(ctrl, shift)
}

impl Hand {
    pub fn new(stage: Rc<Stage>, snap: Rc<Snap>, away: Rc<Away>, views: Rc<Views>) -> Rc<Self> {
        let hand = Rc::new_cyclic(|me| Hand {
            me: Me::new(me),
            stage,
            snap,
            away,
            views,
            drag_check: Timer::default(),
            key_check: Timer::default(),
            face_hovered: Cell::new(false),
            turned: Cell::default(),
            wants_panel: Signal::default(),
        });
        hand.connect();
        hand
    }

    fn connect(&self) {
        let ui = &self.stage.body.ui;
        ui.on_pressed(self.me.call(Hand::press));
        ui.on_dragged(self.me.call(Hand::drag));
        ui.on_released(self.me.call(Hand::release));
        ui.on_asked(self.me.call(|h| h.stage.asked.send(())));
        ui.on_hovered(self.me.link(Hand::hover));
        ui.on_turned(self.me.link(Hand::turn_wheel));
        self.stage.concealed.connect(self.me.link(|h, ()| h.hover(false)));
        // Another display scale: every size in pixels is different now.
        let rescaled = Rc::new(self.me.call(|h| {
            h.snap.take_size();
            h.stage.place();
        }));
        ui.window().on_winit_window_event(move |_, e| {
            if matches!(e, WindowEvent::ScaleFactorChanged { .. }) {
                let f = rescaled.clone();
                Timer::single_shot(Duration::ZERO, move || f());
            }
            EventResult::Propagate
        });
    }

    fn mode(&self) -> Mode {
        self.stage.timing.mode()
    }

    /// Shows what the timer says.
    pub fn show(&self, v: &View) {
        self.stage.body.show_time(v, self.stage.timing.is_stopwatch());
        self.fit();
        self.stage.show_face();
        self.show_icon();
    }

    /// The look and size that belong to what it shows now.
    fn fit(&self) {
        self.stage.show_look();
        self.snap.take_size();
    }

    // ---- Hover ----

    fn is_over(&self) -> bool {
        self.stage.hovered.get() || self.face_hovered.get()
    }

    /// The mouse is on the shape itself, not in one of the corners around it.
    fn is_on(&self) -> bool {
        geometry::is_on(self.stage.body.shape(), input::cursor())
    }

    fn show_icon(&self) {
        let icon = if self.face_hovered.get() || self.stage.hovered.get() && self.is_on() {
            let click = held_click();
            let state = self.stage.timing.state();
            hover_icon(self.action(click), click, state).into()
        } else {
            IconKind::Dot
        };
        self.stage.body.ui.set_action(icon);
        self.views.each(|l| l.set_action(icon));
    }

    fn hover(&self, on: bool) {
        if self.stage.hovered.replace(on) != on {
            self.turned.set(0.0);
            self.fit();
            self.watch_keys();
        }
    }

    /// The working widget in the settings window or the panel.
    pub fn hover_face(&self, on: bool) {
        if self.face_hovered.replace(on) != on {
            self.watch_keys();
        }
    }

    /// While the mouse is over the widget, its icon follows the keys that are held.
    fn watch_keys(&self) {
        self.show_icon();
        if self.is_over() {
            self.key_check.start(TimerMode::Repeated, KEYS, self.me.call(Hand::check_keys));
        } else {
            self.key_check.stop();
        }
    }

    fn check_keys(&self) {
        let (stage, mouse) = (&self.stage, input::cursor());
        // Windows can miss the moment the mouse leaves, which would keep this check running.
        if stage.hovered.get() && !stage.grip.is_pressed() && !stage.body.shape().contains(mouse, stage.body.px(4.0)) {
            stage.hovered.set(false);
            // Slint must know as well, or it will not notice when the mouse comes back.
            stage.body.ui.window().dispatch_event(slint::platform::WindowEvent::PointerExited);
            self.fit();
        }
        if !self.views.are_under(mouse) {
            self.face_hovered.set(false);
        }
        self.show_icon();
        if !self.is_over() {
            self.key_check.stop();
        }
    }

    // ---- Clicks ----

    fn action(&self, click: Click) -> ClickAction {
        let timing = &self.stage.timing;
        let action = self.stage.saved.settings().borrow().clicks.table(self.mode()).get(click, timing.state());
        // On the way to a reminder there is nothing to start or stop.
        let fits = matches!(action, ClickAction::SwitchShape | ClickAction::QuickPanel | ClickAction::Settings);
        if fits || timing.target().is_none() { action } else { ClickAction::NoAction }
    }

    /// Also for the working widget in the settings window.
    pub fn click(&self) {
        let click = held_click();
        self.run(self.action(click), click);
    }

    fn run(&self, a: ClickAction, click: Click) {
        let timing = &self.stage.timing;
        if a != ClickAction::NoAction && shell::animations() {
            self.stage.act(hover_icon(a, click, timing.state()).into());
        }
        match a {
            ClickAction::Start => timing.act(Action::Start),
            ClickAction::Resume => timing.act(Action::Resume),
            ClickAction::Pause => timing.act(Action::Pause),
            ClickAction::Restart => timing.act(Action::Restart),
            ClickAction::Stop => timing.act(Action::Stop),
            ClickAction::SwitchShape => self.switch_shape(),
            ClickAction::QuickPanel => self.wants_panel.send(()),
            ClickAction::Settings => self.views.open_settings(),
            ClickAction::NoAction => {
                if let Some(t) = timing.target() {
                    return self.stage.refuse(t.shows.refusal());
                }
                let (col, mode) = (Column::from(timing.state()), self.mode());
                let changed = self.stage.saved.settings().borrow().clicks.table(mode).is_changed(click, col);
                self.stage.refuse(no_action_message(click, changed, mode));
            }
        }
    }

    pub fn switch_shape(&self) {
        {
            let mut s = self.stage.saved.settings().borrow_mut();
            s.shape = if s.shape == Shape::Pill { Shape::Disc } else { Shape::Pill };
        }
        self.fit();
        self.stage.saved.changed();
    }

    /// The wheel turns over TickLet.
    fn turn_wheel(&self, by: f32) {
        let was = self.turned.get();
        // The other way begins anew.
        let all = if was * by < 0.0 { by } else { was + by };
        let notches = (all / NOTCH).trunc();
        self.turned.set(all - notches * NOTCH);
        if notches != 0.0 {
            self.turn(notches as i32);
        }
    }

    /// With Ctrl that changes its size, as in a browser. Without, it is the time, if the user wants that.
    fn turn(&self, notches: i32) {
        let (ctrl, shift) = input::keys();
        let (size, scrolls) = {
            let s = self.stage.saved.settings().borrow();
            (i32::from(s.size), s.scrolls)
        };
        match (ctrl, shift) {
            (true, false) if !self.stage.seat.is_taken() => self.resize(size + notches * STEP),
            (false, _) if scrolls => self.stage.timing.shift(notches * if shift { MOMENT } else { MINUTE }),
            _ => {}
        }
    }

    pub fn resize(&self, percent: i32) {
        if self.stage.resize(percent) {
            self.fit();
            self.stage.saved.changed();
        }
    }

    pub fn choose_snapped_look(&self, l: SnappedLook) {
        self.stage.saved.settings().borrow_mut().snapped_look = l;
        self.fit();
        self.stage.saved.changed();
    }

    // ---- Dragging ----

    fn press(&self) {
        // In a quick movement the mouse is already elsewhere.
        self.stage.grip.press(input::cursor_of_message(), self.stage.body.shape());
    }

    fn drag(&self) {
        let far = (DRAG_START * self.stage.body.scale()) as i32;
        match self.stage.grip.pull(input::cursor(), input::button_held(), Instant::now(), far) {
            // Placing it by hand may have ended meanwhile, which took it out of the hand.
            Pull::Nothing if !self.stage.grip.is_pressed() => self.drag_check.stop(),
            Pull::Nothing => {}
            Pull::Lost { moving } => {
                self.drag_check.stop();
                if moving {
                    self.end_move();
                }
            }
            Pull::Moved { start, by, picked_up } => {
                let (mut start, mut by) = (start, by);
                if picked_up {
                    let slides = self.stage.seat.slide.get().is_some();
                    self.snap.lift();
                    if slides {
                        // Caught on its way, it goes on from there and not from where it was going.
                        (start, by) = (self.stage.body.shape(), (0, 0));
                        self.stage.grip.hold(input::cursor(), start);
                    }
                    // Some moves are never reported: those that end at the same point of the moving window.
                    self.drag_check.start(TimerMode::Repeated, FRAME, self.me.call(Hand::drag));
                }
                self.carry(start, by);
            }
        }
    }

    /// Follows the mouse from where the widget was picked up.
    fn carry(&self, start: Rect, (dx, dy): (i32, i32)) {
        let stage = &self.stage;
        // Out of a bar it grows around its middle, so that it stays under the mouse.
        let from = self.snap.seen_at();
        let (w, h) = stage.shape_size();
        let to = Rect::new(start.x + (start.w - w) / 2 + dx, start.y + (start.h - h) / 2 + dy, w, h);
        stage.body.set_shape(geometry::keep_visible(to, &self.drag_areas()));
        stage.update_outline();
        if self.over_settings().is_some() {
            self.snap.aim_at_nothing(from);
        } else if !stage.sight.is_full() {
            self.snap.aim(from);
        }
        stage.place();
    }

    /// The taskbar can be a target, so the widget may move over it.
    fn drag_areas(&self) -> Vec<Rect> {
        let all = self.stage.saved.settings().borrow().snap.taskbar || self.stage.sight.is_full();
        screens::screens().into_iter().map(|s| if all { s.all } else { s.work }).collect()
    }

    /// The user drags it out of the settings. From here on its own window is in the hand.
    pub fn take_out(&self) {
        let (stage, mouse) = (&self.stage, input::cursor());
        if !stage.is_inside() || stage.grip.is_pressed() {
            return;
        }
        self.snap.lift();
        let (w, h) = stage.shape_size();
        let r = Rect::new(mouse.0 - w / 2, mouse.1 - h / 2, w, h);
        stage.settle(r);
        stage.grip.hold(mouse, r);
        stage.place();
        stage.come_out(false);
        // The mouse belongs to the settings window, so nothing tells how it moves.
        self.drag_check.start(TimerMode::Repeated, FRAME, self.me.call(Hand::drag));
    }

    /// The place in the settings where it is let go now: in their title bar, or else below that.
    fn over_settings(&self) -> Option<Option<u8>> {
        let mouse = input::cursor();
        let h = self.views.settings_in_view().filter(|h| !self.stage.placing.get() && bars::is_seen_at(*h, mouse))?;
        let f = window::frame(h)?;
        let px = |v: f32| self.stage.body.px(v);
        if mouse.1 - f.y >= px(STRIP) {
            return Some(None);
        }
        let wide = self.stage.body.size_at(self.stage.floating_size().min(HIGHEST / 44.0), self.stage.is_disc(), true).0;
        let from = f.x + px(dialog::menu_width() + ENDS.0);
        let room = (f.x + f.w - px(ENDS.1) - wide - from).max(1);
        Some(Some(((mouse.0 - wide / 2 - from) * 100 / room).clamp(0, 100) as u8))
    }

    pub fn release(&self) {
        if self.stage.grip.is_moving() {
            self.drag_check.stop();
            self.drag();
        }
        match self.stage.grip.release() {
            Some(Released::Move) => self.end_move(),
            Some(Released::Click) if self.is_on() && !self.stage.placing.get() => self.click(),
            Some(Released::Click) | None => {}
        }
    }

    fn end_move(&self) {
        self.put_down();
        // In a bar its own size and place count from here on.
        self.stage.pin.set(None);
        self.snap.hide_landing();
    }

    fn put_down(&self) {
        let stage = &self.stage;
        if let Some(seat) = self.over_settings() {
            stage.go_inside(seat);
            stage.seat_face(seat);
            self.snap.put_back();
            return self.fit();
        }
        if stage.sight.is_full() {
            stage.settle(stage.fitted());
        } else if !self.snap.drop_in_bar() {
            stage.settle(stage.fitted());
            if !stage.placing.get() {
                stage.keep_floating();
            }
        }
        self.fit();
        stage.place();
        self.away.moved_by_hand();
        stage.saved.save();
        self.views.moved.send(());
    }
}

impl From<HoverIcon> for IconKind {
    fn from(i: HoverIcon) -> Self {
        match i {
            HoverIcon::Play => IconKind::Play,
            HoverIcon::Pause => IconKind::Pause,
            HoverIcon::Restart => IconKind::Restart,
            HoverIcon::Stop => IconKind::Stop,
            HoverIcon::Gear => IconKind::Gear,
            HoverIcon::Shape => IconKind::Shape,
            HoverIcon::GreyStop => IconKind::GreyStop,
            HoverIcon::GreyDot => IconKind::GreyDot,
        }
    }
}
