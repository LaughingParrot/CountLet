//! Moving the widget from one place to another: a short slide, or a hop through the edge of a bar.

use super::{
    seat::Slide,
    stage::{right_middle, Stage},
};
use crate::{signal::Me, win::window};
use countlet_core::geometry::{Anchor, Rect};
use slint::{Timer, TimerMode};
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

/// Half of the way between two bars. Matches `gone` in `widget.slint`.
const HOP: Duration = Duration::from_millis(170);
const FRAME: Duration = Duration::from_millis(8);

pub struct Travel {
    me: Me<Travel>,
    stage: Rc<Stage>,
    hop_end: Timer,
    /// Where to appear again, unless that is its bar or its floating place.
    hop_to: Cell<Option<Rect>>,
    frames: Timer,
}

impl Travel {
    pub fn new(stage: Rc<Stage>) -> Rc<Self> {
        Rc::new_cyclic(|me| Travel {
            me: Me::new(me),
            stage,
            hop_end: Timer::default(),
            hop_to: Cell::new(None),
            frames: Timer::default(),
        })
    }

    /// Up and out, then down and in at the new place.
    pub fn hop(&self) {
        if !window::animations() {
            return self.arrive();
        }
        let seat = &self.stage.seat;
        seat.slide.set(None);
        seat.hopping.set(true);
        self.stage.body.ui.set_away(true);
        self.hop_end.start(TimerMode::SingleShot, HOP, self.me.call(|t| {
            t.stage.seat.hopping.set(false);
            t.arrive();
            t.stage.body.ui.set_away(false);
        }));
    }

    /// Appears at a floating place.
    pub fn hop_to(&self, r: Rect) {
        self.hop_to.set(Some(r));
        self.hop();
    }

    /// The user has picked it up on the way.
    pub fn stop(&self) {
        let seat = &self.stage.seat;
        seat.slide.set(None);
        self.hop_to.set(None);
        if seat.hopping.replace(false) {
            self.hop_end.stop();
            self.stage.body.ui.set_away(false);
        }
    }

    fn arrive(&self) {
        let stage = &self.stage;
        if let Some(r) = self.hop_to.take().filter(|_| !stage.seat.is_taken()) {
            return self.move_there(stage.around(r), stage.edge_for(r), false);
        }
        let (end, edge) = match stage.seat_rect() {
            Some(r) => (r, Anchor::Right),
            None if stage.seat.is_taken() => return,
            None => {
                stage.show_look();
                (stage.start_place(), stage.saved.settings().borrow().fixed_edge)
            }
        };
        self.move_there(end, edge, false);
    }

    pub fn move_there(&self, end: Rect, edge: Anchor, slowly: bool) {
        let stage = &self.stage;
        let from = stage.body.shape();
        stage.show_look();
        stage.put_shape(end, edge);
        let slide = slowly && window::animations() && right_middle(from) != right_middle(end);
        stage.seat.slide.set(slide.then(|| {
            let (right, middle) = right_middle(from);
            let x = if edge == Anchor::Right { right - end.w } else { from.x };
            let same_edge = Rect::new(x, middle - end.h / 2, end.w, end.h);
            Slide { from: stage.body.window_spot(same_edge), start: Instant::now() }
        }));
        stage.place();
        if slide {
            self.frames.start(TimerMode::Repeated, FRAME, self.me.call(Travel::next_frame));
        }
    }

    fn next_frame(&self) {
        let stage = &self.stage;
        stage.place();
        if stage.seat.slide.get().is_none_or(|s| s.is_over()) {
            stage.seat.slide.set(None);
            self.frames.stop();
            stage.place();
        }
    }
}
