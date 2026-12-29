//! Moving the widget from one place to another: it glides there, so that the user can follow it with their eyes. Only to
//! another screen it hops.

use super::{
    seat::{Sitting, Slide},
    stage::{right_middle, Stage},
    way,
};
use crate::{
    signal::Me,
    win::{clock, screens, shell},
};
use countlet_core::geometry::{Anchor, Rect};
use slint::{Timer, TimerMode};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

/// Half of the way between two bars. Matches `gone` in `widget.slint`.
const HOP: Duration = Duration::from_millis(170);
const FRAME: Duration = Duration::from_millis(8);
/// How long it takes with something in the way, and how far it is seen going on each side of that.
const PAST: Duration = Duration::from_millis(320);
const DRIFT: f32 = 40.0;
/// In the hand it must keep up with the mouse.
const IN_HAND: Duration = Duration::from_millis(180);

pub struct Travel {
    me: Me<Travel>,
    stage: Rc<Stage>,
    hop_end: Timer,
    /// Where to appear again, unless that is its bar or its floating place.
    hop_to: Cell<Option<Rect>>,
    frames: Timer,
    /// The place in a bar that it had last.
    was: RefCell<Option<Sitting>>,
}

impl Travel {
    pub fn new(stage: Rc<Stage>) -> Rc<Self> {
        Rc::new_cyclic(|me| Travel {
            me: Me::new(me),
            stage,
            hop_end: Timer::default(),
            hop_to: Cell::new(None),
            frames: Timer::default(),
            was: RefCell::default(),
        })
    }

    /// To its bar or its floating place, whichever it has now.
    pub fn go(&self) {
        if self.changes_screen() && shell::animations() {
            self.hop();
        } else {
            self.arrive(true);
        }
    }

    fn changes_screen(&self) -> bool {
        let stage = &self.stage;
        let end = self.hop_to.get().filter(|_| !stage.seat.is_taken()).or_else(|| stage.seat_rect()).unwrap_or_else(|| stage.start_place());
        let on = |r: Rect| screens::screen_at((r.x + r.w / 2, r.y + r.h / 2)).map(|s| s.all);
        on(end) != on(stage.body.shape())
    }

    /// Up and out, then down and in at the new place.
    fn hop(&self) {
        let seat = &self.stage.seat;
        seat.slide.set(None);
        self.stage.pin.set(None);
        self.stage.body.ui.set_strength(1.0);
        seat.hopping.set(true);
        self.stage.body.ui.set_away(true);
        self.hop_end.start(TimerMode::SingleShot, HOP, self.me.call(|t| {
            t.stage.seat.hopping.set(false);
            t.arrive(false);
            t.stage.body.ui.set_away(false);
        }));
    }

    /// To this floating place.
    pub fn go_to(&self, r: Rect) {
        self.hop_to.set(Some(r));
        self.go();
    }

    /// The user has picked it up on the way.
    pub fn stop(&self) {
        let seat = &self.stage.seat;
        if seat.slide.get().is_some() {
            self.stage.body.set_shape(self.seen_at());
            seat.slide.set(None);
            self.stage.body.ui.set_strength(1.0);
        }
        self.hop_to.set(None);
        if seat.hopping.replace(false) {
            self.hop_end.stop();
            self.stage.body.ui.set_away(false);
        }
    }

    fn arrive(&self, slowly: bool) {
        let stage = &self.stage;
        if let Some(r) = self.hop_to.take().filter(|_| !stage.seat.is_taken()) {
            return self.move_there(stage.around(r), stage.edge_for(r), slowly);
        }
        let (end, edge) = match stage.seat_rect() {
            Some(r) => (r, Anchor::Right),
            None if stage.seat.is_taken() => return,
            None => {
                stage.show_look();
                (stage.start_place(), stage.saved.settings().borrow().fixed_edge)
            }
        };
        self.move_there(end, edge, slowly);
    }

    /// Where the user sees it now, also on its way.
    pub fn seen_at(&self) -> Rect {
        let body = &self.stage.body;
        let r = self.stage.shown_shape();
        let spot = body.window_spot(r);
        let now = self.stage.seat.on_the_way(spot);
        Rect { x: r.x + now.0 - spot.0, y: r.y + now.1 - spot.1, ..r }
    }

    pub fn move_there(&self, end: Rect, edge: Anchor, slowly: bool) {
        let stage = &self.stage;
        let from = self.seen_at();
        stage.pin.set(None);
        stage.show_look();
        stage.put_shape(end, edge);
        self.slide(from, end, stage.seat.get(), slowly.then_some(PAST));
    }

    /// Still in the hand, it goes to its place in this bar, or out of that to the mouse.
    pub fn move_in_hand(&self, from: Rect, now: Option<Sitting>) {
        self.slide(from, self.stage.shown_shape(), now, Some(IN_HAND));
    }

    /// `now` is the bar that it goes to, and `most` the longest that a way with something in it, or in the hand, may take.
    fn slide(&self, from: Rect, end: Rect, now: Option<Sitting>, most: Option<Duration>) {
        let (stage, edge) = (&self.stage, self.stage.body.anchor());
        let old = self.was.replace(now.clone());
        let same = old.as_ref().zip(now.as_ref()).is_none_or(|(a, b)| a.window == b.window);
        let slide = most.filter(|_| shell::animations() && !stage.is_out_of_sight() && right_middle(from) != right_middle(end));
        stage.seat.slide.set(slide.map(|most| {
            let (right, middle) = right_middle(from);
            let x = if edge == Anchor::Right { right - end.w } else { from.x };
            let same_edge = Rect::new(x, middle - end.h / 2, end.w, end.h);
            let far = f32::from((end.x - x).unsigned_abs().max((same_edge.y - end.y).unsigned_abs()).min(20_000) as u16);
            let bars: Vec<_> = [now, old].iter().flatten().filter_map(Sitting::strip).collect();
            let first = stage.body.window_spot(same_edge);
            let spot = |p: (i32, i32)| (p.0 + first.0 - same_edge.x, p.1 + first.1 - same_edge.y);
            let past = way::detour(same_edge, end, &bars, same, stage.body.px(DRIFT))
                .map(|d| way::Detour { leave: spot(d.leave), enter: spot(d.enter) });
            let usual = if past.is_some() { PAST } else { Slide::time_for(far / stage.body.scale()) };
            let lasts = if most == IN_HAND { IN_HAND } else { usual };
            Slide { from: first, start: clock::now(), lasts, past }
        }));
        self.show();
        if slide.is_some() {
            self.frames.start(TimerMode::Repeated, FRAME, self.me.call(Travel::next_frame));
        }
    }

    fn show(&self) {
        self.stage.body.ui.set_strength(self.stage.seat.slide.get().map_or(1.0, |s| s.strength()));
        self.stage.place();
    }

    fn next_frame(&self) {
        let stage = &self.stage;
        self.show();
        if stage.seat.slide.get().is_none_or(|s| s.is_over()) {
            stage.seat.slide.set(None);
            self.frames.stop();
            self.show();
        }
    }
}
