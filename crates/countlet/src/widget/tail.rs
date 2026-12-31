//! TickLet says something for a moment. That is drawn in a window of its own beside, below or above TickLet, whose
//! place, shape and size are never touched, so afterwards it is as it was.

use super::{seat::frame_of, stage::Stage};
use crate::{
    parts,
    signal::{Me, Signal},
    win::{screens, shell, window},
    NoteText, TailForm, TailWindow,
};
use countlet_core::{
    note::Button,
    alerts::Fitting,
    geometry::{beside_spot, nearest, Rect},
    spots::{form, Around, Form, Side},
};
use slint::{ComponentHandle, Timer, TimerMode};
use std::{cell::RefCell, rc::Rc, time::Duration};
use windows::Win32::Foundation::HWND;

const LEAVES: Duration = Duration::from_millis(300);
const LOOK: Duration = Duration::from_millis(30);
/// While TickLet is being dragged.
const FOLLOW: Duration = Duration::from_millis(8);
/// Between TickLet and the line below it.
const GAP: f32 = 4.0;

/// How TickLet and the room around it were when the message was placed.
type Was = (Rect, bool, bool, Option<Around>);

struct Saying {
    window: TailWindow,
    form: Form,
    was: Was,
    leaving: bool,
    /// Out of sight, because TickLet is on its way to another place.
    away: bool,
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
        (self.stage.seen_at(), self.stage.is_disc(), self.stage.is_hidden(), self.in_bar())
    }

    /// The one that TickLet sits in.
    fn taskbar(&self) -> Option<HWND> {
        self.stage.seat.taskbar().filter(|_| !self.stage.is_inside())
    }

    /// The screen that TickLet is on, as far as it may be used.
    fn area(&self) -> Rect {
        let shape = self.stage.seen_at();
        let screen = screens::screen_at((shape.x + shape.w / 2, shape.y + shape.h / 2)).filter(|_| self.stage.sight.is_full());
        screen.map(|s| s.all).or_else(|| nearest(shape, &screens::work_areas())).unwrap_or(shape)
    }

    /// What is free beside it in its bar, if it sits in one.
    fn in_bar(&self) -> Option<Around> {
        let shape = self.stage.seen_at();
        let in_place = self.stage.saved.settings().borrow().alerts.fitting == Fitting::InPlace;
        self.stage.seat.with(|s| {
            let Some(frame) = frame_of(s.window, s.taskbar) else { return Around::Bar { free: None, over: None } };
            let mut gaps = s.bar.free.iter().map(|(from, to)| (frame.x + from, frame.x + to));
            let free = gaps.find(|(from, to)| *from <= shape.x && shape.x + shape.w <= *to);
            Around::Bar { free, over: in_place.then_some(frame.x) }
        })
    }

    fn around(&self) -> Around {
        self.in_bar().unwrap_or_else(|| {
            let a = self.area();
            Around::Open(a.x, a.x + a.w)
        })
    }

    /// Chooses the form, which `t` has afterwards.
    fn choose(&self, t: &TailWindow) -> Form {
        if self.stage.is_inside() {
            // It is a part of the settings there and cannot grow.
            t.set_form(TailForm::Flap);
            return Form::Flap;
        }
        t.set_form(TailForm::Right);
        let wide = (t.get_needed() * self.stage.body.scale()).ceil() as i32;
        let form = form(self.stage.seen_at(), self.around(), wide);
        t.set_form(form.into());
        form
    }

    /// Where the window belongs, in the size that it has. Its text stays where it is when the buttons come.
    fn spot(&self, t: &TailWindow, form: Form) -> (i32, i32) {
        let (shape, scale) = (self.stage.seen_at(), self.stage.body.scale());
        let px = |v: f32| (v * scale).ceil() as i32;
        let (wide, high, more) = (px(t.get_needed()), px(t.get_high()), px(t.get_buttons_height()));
        let shut = if t.get_spread() { high - more } else { high };
        let area = self.area();
        let (r, up) = match form {
            Form::Flap => {
                let r = beside_spot(shape, (wide, shut), area, px(GAP), false);
                (r, r.y < shape.y)
            }
            _ => {
                let x = if form == Form::Grown(Side::Left) { shape.x - wide } else { shape.x };
                (Rect::new(x, shape.y, wide, shut), shape.y + shut + more > area.y + area.h)
            }
        };
        t.set_up(up);
        let above = if up { high - shut } else { 0 };
        let mut y = r.y - above;
        let mut drop = 0.0;
        if form != Form::Flap {
            // Exactly as high as TickLet is drawn, or one would see a step where they meet.
            let lead = if up && t.get_spread() { t.get_buttons_height() * scale } else { 0.0 };
            let exact = shape.y as f32 + self.stage.body.drawn_below(self.stage.size()) - lead;
            y = exact.floor() as i32;
            drop = (exact - exact.floor()) / scale;
        }
        t.set_drop(drop);
        let start = if form == Form::Flap { 0 } else { shape.w };
        self.stage.set_message_at(Some(Rect::new(r.x, y, start + wide, high)));
        pretend!(also |d| {
            d.tail_at.set(Rect::new(r.x, y, start + wide, high));
        });
        (r.x, y)
    }

    /// False if TickLet is out of sight. `answered` gets the button, and
    /// nothing for a click on a message without any.
    pub fn say(&self, note: NoteText, answered: Rc<dyn Fn(Option<Button>)>) -> bool {
        if self.stage.is_hidden() {
            return false;
        }
        let Ok(t) = window::quietly(TailWindow::new) else { return false };
        let asks = !(note.first.is_empty() && note.second.is_empty());
        t.set_note(note);
        t.set_still(!shell::animations());
        self.dress(&t);
        let form = self.choose(&t);
        let spot = self.spot(&t, form);
        let f = answered.clone();
        t.on_answered(move |i| f(Button::at(i)));
        t.on_clicked(self.me.call(move |me| if asks { me.open(true) } else { answered(None) }));
        t.on_asked(self.me.call(|me| me.asked.send(())));
        t.on_hovered(self.me.link(Tail::open));
        let above = self.stage.body.handle();
        let (taskbar, away) = (self.taskbar(), self.stage.is_on_the_way());
        let shown = parts::show(&t, spot, move |t, h| {
            window::make_floating(h, false);
            window::belong_to(h, taskbar);
            window::move_to(h, spot.0, spot.1);
            if let Some(above) = above {
                window::put_below(h, above);
            }
            if away {
                window::conceal(h, true);
            }
            t.set_shown(true);
        });
        if !shown {
            if self.now.borrow().is_none() {
                self.stage.set_message_at(None);
            }
            return false;
        }
        pretend!(also |d| d.tail.replace(t.as_weak()));
        self.end.stop();
        self.look.start(TimerMode::Repeated, LOOK, self.me.call(Tail::check));
        let new = Saying { window: t, form, was: self.state(), leaving: false, away };
        if let Some(old) = self.now.replace(Some(new)) {
            parts::close(old.window);
        }
        self.stage.speak(form != Form::Flap);
        true
    }

    /// As TickLet is now.
    fn dress(&self, t: &TailWindow) {
        let (body, inside) = (&self.stage.body, self.stage.is_inside());
        t.set_ground(self.stage.ground());
        t.set_size(if inside { 1.0 } else { self.stage.size() });
        t.set_snapped(!inside && self.stage.seat.is_snapped());
        t.set_body(self.stage.seen_at().w as f32 / body.scale());
    }

    /// The mouse is on the message, so that its buttons come. They stay until it leaves.
    fn open(&self, on: bool) {
        if let Some(s) = self.now.borrow().as_ref().filter(|_| on) {
            s.window.set_open(true);
            self.place(&s.window, s.form);
        }
    }

    /// The countdown in it goes on.
    pub fn count(&self, note: NoteText) {
        if let Some(s) = self.now.borrow().as_ref().filter(|s| !s.leaving) {
            let before = s.window.get_needed();
            s.window.set_note(note);
            if s.window.get_needed() != before {
                self.place(&s.window, s.form);
            }
        }
    }

    pub fn is_held(&self) -> bool {
        self.now.borrow().as_ref().is_some_and(|s| !s.leaving && s.window.get_held())
    }

    fn place(&self, t: &TailWindow, form: Form) {
        let (x, y) = self.spot(t, form);
        if let Some(h) = window::handle(t.window()) {
            window::belong_to(h, self.taskbar());
            window::move_to(h, x, y);
        }
    }

    /// TickLet is moved, used, or needs its place for itself. The message goes with it.
    fn check(&self) {
        let state = self.state();
        if state.2 {
            return self.remove();
        }
        let wait = if self.stage.grip.is_pressed() { FOLLOW } else { LOOK };
        if self.look.interval() != wait {
            self.look.set_interval(wait);
        }
        let mut now = self.now.borrow_mut();
        let Some(s) = now.as_mut() else { return };
        let away = self.stage.is_on_the_way();
        if s.away != away {
            s.away = away;
            if let Some(h) = window::handle(s.window.window()) {
                window::conceal(h, away);
            }
            pretend!(also |d| d.tail_away.set(away));
        }
        if let (Some(h), Some(above)) = (window::handle(s.window.window()), self.stage.body.handle()) {
            window::keep_below(h, above);
        }
        if s.was == state {
            return;
        }
        s.was = state;
        self.dress(&s.window);
        s.form = self.choose(&s.window);
        self.place(&s.window, s.form);
        self.stage.speak(s.form != Form::Flap);
    }

    pub fn close(&self) {
        if let Some(s) = self.now.borrow_mut().as_mut().filter(|s| !s.leaving) {
            s.leaving = true;
            s.window.set_shown(false);
            self.end.start(TimerMode::SingleShot, LEAVES, self.me.call(Tail::remove));
        }
    }

    fn remove(&self) {
        self.look.stop();
        self.end.stop();
        self.stage.set_message_at(None);
        self.stage.speak(false);
        if let Some(s) = self.now.take() {
            parts::close(s.window);
        }
    }
}
