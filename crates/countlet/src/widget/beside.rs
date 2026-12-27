//! TickLet and the settings window never cover each other. It moves beside that window, or to the taskbar when the window
//! fills the screen, and goes back when nothing is in the way any more.

use super::{
    snap::{Held, Snap},
    stage::Stage,
    travel::Travel,
};
use crate::{
    parts::views::Views,
    signal::Me,
    win::{bars, clock, screens, window},
};
use countlet_core::{
    geometry::{nearest, overlap, place_beside, Rect},
    settings::Place,
};
use slint::{Timer, TimerMode};
use std::{cell::Cell, rc::Rc, time::Duration};
use windows::Win32::Foundation::HWND;

/// For what no event tells, such as another app in front.
const LOOK: Duration = Duration::from_millis(400);
/// A hop is over by then.
const SOON: Duration = Duration::from_millis(200);
/// How long until a taskbar without room is read again.
const FULL: Duration = Duration::from_secs(2);
/// Kept free between the two.
const GAP: f32 = 12.0;

pub struct Beside {
    me: Me<Beside>,
    stage: Rc<Stage>,
    travel: Rc<Travel>,
    snap: Rc<Snap>,
    views: Rc<Views>,
    look: Timer,
    soon: Timer,
    /// Where the settings window was when the taskbar was read, and when that was.
    read: Cell<Option<(Rect, Duration)>>,
}

impl Beside {
    pub fn new(stage: Rc<Stage>, travel: Rc<Travel>, snap: Rc<Snap>, views: Rc<Views>) -> Rc<Self> {
        let b = Rc::new_cyclic(|me| Beside {
            me: Me::new(me),
            stage,
            travel,
            snap,
            views,
            look: Timer::default(),
            soon: Timer::default(),
            read: Cell::default(),
        });
        b.views.moved.connect(b.me.link(|b, ()| b.look()));
        b.snap.no_rest().connect(b.me.link(|b, ()| {
            b.go_beside(&screens::work_areas());
        }));
        b
    }

    /// The settings window as the user sees it. A maximised one reaches a little over the edges of the screen.
    fn frame(&self) -> Option<(HWND, Rect, bool)> {
        let h = self.views.settings_in_view()?;
        let (frame, fills) = (window::frame(h)?, window::is_maximised(h));
        let area = nearest(frame, &screens::work_areas()).filter(|_| fills);
        Some((h, area.unwrap_or(frame), fills))
    }

    pub fn look(&self) {
        if self.views.settings.borrow().is_none() {
            self.look.stop();
            return self.go_home();
        }
        if !self.look.running() {
            self.look.start(TimerMode::Repeated, LOOK, self.me.call(Beside::look));
        }
        let Some((_, frame, fills)) = self.frame() else { return self.go_home() };
        let stage = &self.stage;
        if stage.grip.is_moving() || stage.is_off() || stage.sight.is_full() {
            return;
        }
        if stage.seat.hopping.get() {
            return self.soon.start(TimerMode::SingleShot, SOON, self.me.call(Beside::look));
        }
        let held = self.snap.held();
        if !window::ours_in_front() {
            let title_bar = self.snap.place_now() == Place::TitleBar;
            // Start, Search and the desktop leave the settings window in view, so it stays where it is.
            if held != Held::No && (fills || title_bar) && bars::is_suitable(window::front_window()) {
                return self.go_home();
            }
            if held == Held::No {
                return;
            }
        }
        let floats = self.snap.place_now() == Place::Free;
        if held == Held::Taskbar && !fills {
            // At once to its new place, not first behind the window.
            let home = stage.start_place();
            if !floats || !overlap(home, frame) || !self.go_beside_from(home, frame, &own_area(frame)) {
                self.go_home();
            }
            return;
        }
        if stage.seat.taskbar().is_some() {
            return;
        }
        if !overlap(stage.body.shape(), frame) {
            if held == Held::Beside && floats && !overlap(stage.start_place(), frame) {
                self.go_home();
            }
            return;
        }
        if fills || !self.go_beside(&own_area(frame)) {
            self.go_to_taskbar(frame);
        }
    }

    fn go_to_taskbar(&self, frame: Rect) {
        let now = clock::now();
        if self.read.get().is_some_and(|(f, at)| f == frame && now < at + FULL) {
            return;
        }
        self.read.set(Some((frame, now)));
        if !self.snap.rest(frame) {
            self.go_beside(&screens::work_areas());
        }
    }

    /// Gives whether there is room.
    fn go_beside(&self, areas: &[Rect]) -> bool {
        let Some((_, frame, _)) = self.frame() else { return false };
        let from = self.stage.as_floating(self.stage.body.shape());
        if !overlap(self.stage.body.shape(), frame) {
            return true;
        }
        self.go_beside_from(from, frame, areas)
    }

    fn go_beside_from(&self, from: Rect, frame: Rect, areas: &[Rect]) -> bool {
        let Some(to) = place_beside(from, frame, areas, self.stage.body.px(GAP)) else { return false };
        if self.stage.seat.is_taken() {
            self.snap.leave_seat();
        }
        self.snap.hold_beside();
        self.travel.hop_to(to);
        self.stage.show_or_hide();
        true
    }

    fn go_home(&self) {
        self.soon.stop();
        self.read.set(None);
        self.snap.go_home();
    }
}

/// The part of the screen that is around this window.
fn own_area(frame: Rect) -> Vec<Rect> {
    nearest(frame, &screens::work_areas()).into_iter().collect()
}
