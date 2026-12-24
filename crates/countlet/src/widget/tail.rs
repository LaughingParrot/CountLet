//! TickLet grows to one side for a moment to say something. Only a window below it is drawn for that: its own place,
//! shape and size are never touched, so afterwards it is as it was.

use super::{seat::frame_of, stage::Stage};
use crate::{
    parts,
    signal::{Me, Signal},
    win::window,
    TailWindow,
};
use countlet_core::{
    engine::{Mode, State},
    geometry::{nearest, Rect},
    spots::{growth, Side},
};
use slint::{Timer, TimerMode};
use std::{cell::RefCell, rc::Rc, time::Duration};

const LEAVES: Duration = Duration::from_millis(300);
const LOOK: Duration = Duration::from_millis(30);
/// The end of a timer is more important than anything else.
const LAST_SECS: u64 = 10;

/// How TickLet was when it began to grow. As soon as something is different, it is small again.
type Was = (Rect, bool, bool);

pub struct Tail {
    me: Me<Tail>,
    stage: Rc<Stage>,
    window: RefCell<Option<(TailWindow, Was)>>,
    end: Timer,
    look: Timer,
    /// The mouse has come to the text, which is here together with TickLet.
    pub touched: Signal<Rect>,
}

impl Tail {
    pub fn new(stage: Rc<Stage>) -> Rc<Self> {
        Rc::new_cyclic(|me| Tail {
            me: Me::new(me),
            stage,
            window: RefCell::default(),
            end: Timer::default(),
            look: Timer::default(),
            touched: Signal::default(),
        })
    }

    fn state(&self) -> Was {
        (self.stage.body.shape(), self.stage.is_disc(), self.stage.is_hidden())
    }

    /// Nobody uses TickLet just now, and it has nothing to say of its own for so long.
    fn may_grow(&self, stays: Duration) -> bool {
        let s = &self.stage;
        let v = s.timing.view();
        let ends = s.timing.mode() == Mode::Timer && v.state == State::Running && v.secs <= LAST_SECS + stays.as_secs();
        let used = s.hovered.get() || s.grip.is_pressed() || s.seat.hopping.get() || s.seat.slide.get().is_some_and(|m| !m.is_over());
        !(s.is_hidden() || s.sight.is_full() || used || ends || v.alerting || v.state == State::TimeUp)
    }

    /// The free space around TickLet, from its left to its right end: in its bar, or on its screen.
    fn room(&self) -> Option<(i32, i32)> {
        let shape = self.stage.body.shape();
        if !self.stage.seat.is_taken() {
            return nearest(shape, &window::work_areas()).map(|a| (a.x, a.x + a.w));
        }
        self.stage.seat.with(|s| {
            let frame = frame_of(s.window, s.taskbar)?;
            let free = s.bar.free.iter().map(|(from, to)| (frame.x + from, frame.x + to));
            free.into_iter().find(|(from, to)| *from <= shape.x && shape.x + shape.w <= *to)
        })?
    }

    /// Says the first text, or the shorter one. False if that is not possible now.
    pub fn say(&self, long: &str, short: &str, stays: Duration, clicked: impl Fn() + 'static) -> bool {
        if !self.may_grow(stays) {
            return false;
        }
        let Ok(t) = window::quietly(TailWindow::new) else { return false };
        let (body, scale) = (&self.stage.body, self.stage.body.scale());
        let shape = body.shape();
        t.set_long(long.into());
        t.set_short(short.into());
        t.set_dark(self.stage.is_dark());
        t.set_still(!window::animations());
        t.set_size(self.stage.seat.size());
        t.set_body(shape.w as f32 / scale);
        let lengths = [t.get_long_width(), t.get_short_width()].map(|w| (w * scale).ceil() as i32);
        let Some((which, side)) = self.room().and_then(|room| growth(shape, room, &lengths)) else { return false };
        t.set_brief(which == 1);
        t.set_left(side == Side::Left);
        let x = if side == Side::Left { shape.x - lengths[which] } else { shape.x };
        let spot = (x, shape.y);
        let above = body.handle();
        let whole = Rect::new(spot.0, spot.1, shape.w + lengths[which], shape.h);
        t.on_touched(self.me.call(move |me: &Tail| me.touched.send(whole)));
        t.on_clicked(self.me.call(move |me: &Tail| {
            me.remove();
            clicked();
        }));
        let shown = parts::show(&t, spot, move |t, h| {
            window::make_floating(h, false);
            window::move_to(h, spot.0, spot.1);
            if let Some(above) = above {
                window::put_below(h, above);
            }
            t.set_shown(true);
        });
        if !shown {
            return false;
        }
        pretend!(also |d| d.tail.replace(slint::ComponentHandle::as_weak(&t)));
        if let Some((old, _)) = self.window.replace(Some((t, self.state()))) {
            parts::close(old);
        }
        self.look.start(TimerMode::Repeated, LOOK, self.me.call(Tail::check));
        self.end.start(TimerMode::SingleShot, stays, self.me.call(Tail::close));
        true
    }

    /// The user moves TickLet or changes its shape, or its window moves. That goes first.
    fn check(&self) {
        let same = self.window.borrow().as_ref().is_some_and(|(_, was)| *was == self.state());
        if !same || !self.may_grow(Duration::ZERO) {
            self.remove();
        }
    }

    pub fn close(&self) {
        if let Some((t, _)) = self.window.borrow().as_ref() {
            t.set_shown(false);
            self.end.start(TimerMode::SingleShot, LEAVES, self.me.call(Tail::remove));
        }
    }

    fn remove(&self) {
        self.look.stop();
        self.end.stop();
        if let Some((t, _)) = self.window.take() {
            parts::close(t);
        }
    }
}
