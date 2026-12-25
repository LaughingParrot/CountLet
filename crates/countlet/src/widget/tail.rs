//! TickLet says something for a moment. That is drawn in a window of its own beside, below or above TickLet, whose
//! place, shape and size are never touched, so afterwards it is as it was.

use super::{seat::frame_of, stage::Stage};
use crate::{
    parts,
    signal::{Me, Signal},
    win::{clock, screens, shell, window},
    TailForm, TailWindow,
};
use countlet_core::{
    alerts::Fitting,
    engine::{Mode, State},
    geometry::{message_spot, nearest, Rect},
    spots::{form, Form, Side},
    status::squeezed,
};
use slint::{ComponentHandle, Timer, TimerMode};
use std::{cell::RefCell, rc::Rc, time::Duration};

const LEAVES: Duration = Duration::from_millis(300);
const LOOK: Duration = Duration::from_millis(30);
/// The end of a timer is more important than anything else.
const LAST_SECS: u64 = 10;
/// Between TickLet and its flap.
const GAP: f32 = 3.0;

/// How TickLet was when it began to say something.
type Was = (Rect, bool, bool);

/// What it says: the whole, and only what matters most.
#[derive(Clone)]
struct Words {
    long: String,
    short: String,
    clicked: Rc<dyn Fn()>,
}

struct Saying {
    window: TailWindow,
    form: Form,
    was: Was,
    words: Words,
    until: Duration,
}

pub struct Tail {
    me: Me<Tail>,
    stage: Rc<Stage>,
    now: RefCell<Option<Saying>>,
    end: Timer,
    look: Timer,
    /// A click with the other mouse button.
    pub asked: Signal,
}

impl From<Form> for TailForm {
    fn from(f: Form) -> Self {
        match f {
            Form::Grown(Side::Right) => TailForm::Right,
            Form::Grown(Side::Left) => TailForm::Left,
            Form::Inside => TailForm::Inside,
            Form::Flap => TailForm::Flap,
        }
    }
}

impl Tail {
    pub fn new(stage: Rc<Stage>) -> Rc<Self> {
        Rc::new_cyclic(|me| Tail {
            me: Me::new(me),
            stage,
            now: RefCell::default(),
            end: Timer::default(),
            look: Timer::default(),
            asked: Signal::default(),
        })
    }

    fn state(&self) -> Was {
        (self.stage.body.shape(), self.stage.is_disc(), self.stage.is_hidden())
    }

    /// Nobody uses TickLet just now, and it has nothing to say of its own for so long. Only then may a text lie against
    /// it or in the place of its time.
    fn is_calm(&self, stays: Duration) -> bool {
        let s = &self.stage;
        let v = s.timing.view();
        let ends = s.timing.mode() == Mode::Timer && v.state == State::Running && v.secs <= LAST_SECS + stays.as_secs();
        let used = s.hovered.get() || s.grip.is_pressed() || s.seat.hopping.get() || s.seat.slide.get().is_some_and(|m| !m.is_over());
        !(s.sight.is_full() || used || ends || v.alerting || v.state == State::TimeUp)
    }

    /// The screen that TickLet is on, as far as it may be used.
    fn area(&self) -> Rect {
        let shape = self.stage.body.shape();
        let screen = screens::screen_at((shape.x + shape.w / 2, shape.y + shape.h / 2)).filter(|_| self.stage.sight.is_full());
        screen.map(|s| s.all).or_else(|| nearest(shape, &screens::work_areas())).unwrap_or(shape)
    }

    /// The space around TickLet that it may use, from its left to its right end.
    fn room(&self) -> Option<(i32, i32)> {
        let shape = self.stage.body.shape();
        let anywhere = self.stage.saved.settings().borrow().alerts.fitting == Fitting::InPlace;
        if anywhere || !self.stage.seat.is_taken() {
            let a = self.area();
            return Some((a.x, a.x + a.w));
        }
        self.stage.seat.with(|s| {
            let frame = frame_of(s.window, s.taskbar)?;
            let free = s.bar.free.iter().map(|(from, to)| (frame.x + from, frame.x + to));
            free.into_iter().find(|(from, to)| *from <= shape.x && shape.x + shape.w <= *to)
        })?
    }

    /// Says the first text, or the shorter one where there is little room. False if TickLet is out of sight.
    pub fn say(&self, long: &str, short: &str, stays: Duration, clicked: impl Fn() + 'static) -> bool {
        let words = Words { long: long.into(), short: short.into(), clicked: Rc::new(clicked) };
        !self.stage.is_hidden() && self.show(words, clock::now() + stays, self.is_calm(stays))
    }

    /// Chooses the form and the text, both of which `t` has afterwards.
    fn choose(&self, t: &TailWindow, words: &Words) -> Form {
        let (shape, scale) = (self.stage.body.shape(), self.stage.body.scale());
        let wide = |form: Form, text: &String| {
            t.set_form(form.into());
            t.set_text(text.into());
            (t.get_needed() * scale).ceil() as i32
        };
        let beside = [&words.long, &words.short].map(|w| wide(Form::Grown(Side::Right), w));
        // A disc has no place for a text.
        let small = std::iter::once(words.short.clone()).chain(squeezed(&words.short));
        let small: Vec<_> = small.filter(|_| !self.stage.is_disc()).collect();
        let inside: Vec<_> = small.iter().map(|w| wide(Form::Inside, w)).collect();
        let (form, i) = form(shape, self.room(), &beside, &inside);
        let text = match form {
            Form::Inside => &small[i],
            Form::Grown(_) if i == 1 => &words.short,
            _ => &words.long,
        };
        wide(form, text);
        form
    }

    /// Where the window belongs, in the size that it has.
    fn spot(&self, t: &TailWindow, form: Form) -> (i32, i32) {
        let (shape, scale) = (self.stage.body.shape(), self.stage.body.scale());
        let [wide, high] = [t.get_needed(), t.get_high()].map(|v| (v * scale).ceil() as i32);
        match form {
            Form::Grown(Side::Left) => (shape.x - wide, shape.y),
            Form::Grown(Side::Right) | Form::Inside => (shape.x, shape.y),
            Form::Flap => {
                let r = message_spot(shape, (wide, high), self.area(), (GAP * scale) as i32);
                (r.x, r.y)
            }
        }
    }

    fn show(&self, words: Words, until: Duration, calm: bool) -> bool {
        let Ok(t) = window::quietly(TailWindow::new) else { return false };
        let body = &self.stage.body;
        t.set_dark(self.stage.is_dark());
        t.set_still(!shell::animations());
        t.set_size(self.stage.seat.size());
        t.set_body(body.shape().w as f32 / body.scale());
        let form = if calm { self.choose(&t, &words) } else { Form::Flap };
        if form == Form::Flap {
            t.set_form(TailForm::Flap);
            t.set_text(words.long.as_str().into());
        }
        t.on_clicked(self.me.call(Tail::click));
        t.on_asked(self.me.call(|me| me.asked.send(())));
        // The time comes back as soon as somebody wants to see or use it.
        t.on_touched(self.me.call(|me| {
            if me.now.borrow().as_ref().is_some_and(|s| s.form == Form::Inside) {
                me.fold();
            }
        }));
        let spot = self.spot(&t, form);
        let above = body.handle().filter(|_| form != Form::Inside);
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
        pretend!(also |d| d.tail.replace(t.as_weak()));
        self.look.start(TimerMode::Repeated, LOOK, self.me.call(Tail::check));
        self.end.start(TimerMode::SingleShot, until.saturating_sub(clock::now()), self.me.call(Tail::close));
        if let Some(old) = self.now.replace(Some(Saying { window: t, form, was: self.state(), words, until })) {
            parts::close(old.window);
        }
        true
    }

    /// TickLet is moved, used, or needs its place for itself. The message goes on beside it.
    fn check(&self) {
        let state = self.state();
        if state.2 {
            return self.remove();
        }
        let same = match self.now.borrow_mut().as_mut() {
            None => return,
            Some(s) if s.form == Form::Flap => {
                if std::mem::replace(&mut s.was, state) != state {
                    let (x, y) = self.spot(&s.window, Form::Flap);
                    window::handle(s.window.window()).into_iter().for_each(|h| window::move_to(h, x, y));
                }
                return;
            }
            Some(s) => s.was == state,
        };
        if !same || !self.is_calm(Duration::ZERO) {
            self.fold();
        }
    }

    /// Says the rest of the time in a flap.
    fn fold(&self) {
        let rest = self.now.borrow().as_ref().map(|s| (s.words.clone(), s.until));
        if let Some((words, until)) = rest {
            if until <= clock::now() || !self.show(words, until, false) {
                self.remove();
            }
        }
    }

    fn click(&self) {
        let clicked = self.now.borrow().as_ref().map(|s| s.words.clicked.clone());
        self.remove();
        clicked.into_iter().for_each(|f| f());
    }

    pub fn close(&self) {
        if let Some(s) = self.now.borrow().as_ref() {
            s.window.set_shown(false);
            self.end.start(TimerMode::SingleShot, LEAVES, self.me.call(Tail::remove));
        }
    }

    fn remove(&self) {
        self.look.stop();
        self.end.stop();
        if let Some(s) = self.now.take() {
            parts::close(s.window);
        }
    }
}
