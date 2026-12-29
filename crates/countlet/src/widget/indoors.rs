//! There is only one TickLet. While the user is in the settings it is there, and it goes back to its place when they leave.

use super::{snap::Snap, stage::Stage};
use crate::{
    parts::views::Views,
    signal::Me,
    win::{bars, window},
};
use countlet_core::{geometry::overlap, settings::Place};
use slint::{Timer, TimerMode};
use std::{cell::Cell, rc::Rc, time::Duration};
use windows::Win32::Foundation::HWND;

/// For what no event tells, such as another app in front.
const LOOK: Duration = Duration::from_millis(200);

pub struct Indoors {
    me: Me<Indoors>,
    stage: Rc<Stage>,
    snap: Rc<Snap>,
    views: Rc<Views>,
    look: Timer,
    /// The settings window was in view at the last look.
    seen: Cell<bool>,
    /// It was in front at the last look.
    front: Cell<bool>,
    /// The user was in it since TickLet came there.
    used: Cell<bool>,
    /// It came only because the settings cover its title bar.
    waits: Cell<bool>,
}

impl Indoors {
    pub fn new(stage: Rc<Stage>, snap: Rc<Snap>, views: Rc<Views>) -> Rc<Self> {
        let i = Rc::new_cyclic(|me| Indoors {
            me: Me::new(me),
            stage,
            snap,
            views,
            look: Timer::default(),
            seen: Cell::default(),
            front: Cell::default(),
            used: Cell::default(),
            waits: Cell::default(),
        });
        i.views.moved.connect(i.me.link(|i, ()| i.look()));
        i
    }

    pub fn look(&self) {
        let Some(settings) = self.views.settings_in_view() else {
            if self.views.settings.borrow().is_none() {
                self.look.stop();
            }
            self.seen.set(false);
            self.front.set(false);
            return self.leave();
        };
        if !self.look.running() {
            self.look.start(TimerMode::Repeated, LOOK, self.me.call(Indoors::look));
        }
        let stage = &self.stage;
        if stage.grip.is_moving() || stage.placing.get() {
            return;
        }
        let in_use = stage.settings_in_front();
        let came = in_use && !self.front.get();
        self.front.set(in_use);
        // Opened, or in front again.
        if !self.seen.replace(true) || came && !stage.is_inside() {
            // Out of a title bar it goes into the one of the settings, and from anywhere else to its place below that.
            let title = stage.seat.title_bar().is_some().then(|| self.own_seat());
            return self.enter(title, false);
        }
        if !stage.is_inside() {
            self.used.set(false);
            if in_use && self.is_over_seat(settings) {
                self.enter(Some(self.own_seat()), true);
            }
        } else if in_use {
            self.used.set(true);
            // Without a title bar to go back to, it stays until the user goes on.
            if self.waits.get() && self.stage.seat.title_bar().is_some() && !self.is_over_seat(settings) {
                self.leave();
            }
        } else if self.used.get() && bars::is_in_use(window::front_window()) {
            self.leave();
        }
    }

    /// Where the user wants it in the title bar of the settings.
    fn own_seat(&self) -> u8 {
        self.stage.saved.settings().borrow().seat_in_settings.unwrap_or(100)
    }

    fn is_over_seat(&self, settings: HWND) -> bool {
        let seat = self.stage.seat.title_bar().and_then(|_| self.stage.seat_rect());
        seat.zip(window::frame(settings)).is_some_and(|(s, f)| overlap(s, f))
    }

    fn enter(&self, seat: Option<u8>, waits: bool) {
        self.waits.set(waits);
        self.used.set(false);
        self.stage.go_inside(seat);
    }

    fn leave(&self) {
        self.waits.set(false);
        self.used.set(false);
        // It may be on its way to another app, and appears once it is there.
        let follows = self.stage.saved.settings().borrow().snap.follow && self.snap.place_now() == Place::TitleBar && !self.snap.is_at_work();
        self.stage.come_out(follows);
    }
}
