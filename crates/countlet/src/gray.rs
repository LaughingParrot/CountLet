//! Grayscale: by the plan of the night, by hand, or for a few seconds to see what it is like.

use crate::{
    parts::saved::Saved,
    signal::{Me, Signal},
    win::{clock, gray},
};
use countlet_core::gray::Gray;
use slint::{Timer, TimerMode};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

const TRIAL: Duration = Duration::from_secs(5);
/// The clock can be changed meanwhile, so it looks again at least every minute.
const LONGEST: u32 = 60;

pub struct GrayScreen {
    me: Me<GrayScreen>,
    saved: Rc<Saved>,
    gray: RefCell<Gray>,
    /// The screens have no colours now.
    is_on: Cell<bool>,
    next: Timer,
    trial: Timer,
    /// It was turned on or off.
    pub turned: Signal,
}

impl GrayScreen {
    pub fn new(saved: Rc<Saved>) -> Rc<Self> {
        Rc::new_cyclic(|me| GrayScreen {
            me: Me::new(me),
            saved,
            gray: RefCell::default(),
            is_on: Cell::default(),
            next: Timer::default(),
            trial: Timer::default(),
            turned: Signal::default(),
        })
    }

    pub fn is_on(&self) -> bool {
        self.is_on.get()
    }

    /// Makes the screens as they should be now.
    pub fn sync(&self) {
        let (plan, frozen) = {
            let s = self.saved.settings().borrow();
            (s.sleeps().then(|| s.health.sleep.gray_at(clock::secs_of_day())).flatten(), s.is_frozen(clock::utc()))
        };
        match plan {
            Some((_, until)) => {
                let wait = Duration::from_secs(until.clamp(1, LONGEST).into());
                self.next.start(TimerMode::SingleShot, wait, self.me.call(GrayScreen::sync));
            }
            None => self.next.stop(),
        }
        let on = self.gray.borrow_mut().now(plan.map(|(on, _)| on)) && !frozen || self.trial.running();
        if on != self.is_on.get() && gray::set(on) {
            self.is_on.set(on);
            self.turned.send(());
        }
    }

    /// The user's own choice, until the plan changes the next time. False if Windows did not do it.
    pub fn choose(&self, on: bool) -> bool {
        self.trial.stop();
        self.sync();
        self.gray.borrow_mut().choose(on);
        self.sync();
        self.is_on.get() == on
    }

    /// Shows it for a few seconds. False if Windows did not do it.
    pub fn try_out(&self) -> bool {
        self.trial.start(TimerMode::SingleShot, TRIAL, self.me.call(GrayScreen::sync));
        self.sync();
        self.is_on.get()
    }

    /// CountLet closes.
    pub fn end(&self) {
        self.next.stop();
        self.trial.stop();
        gray::set(false);
    }
}
