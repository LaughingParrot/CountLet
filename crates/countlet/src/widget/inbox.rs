//! What TickLet has said lately. The messages wait for a while, and the mouse on TickLet opens them below it, where
//! they can be read and answered.

use super::stage::Stage;
use crate::{
    parts,
    signal::Me,
    win::{clock, window},
    InboxWindow, Told,
};
use countlet_core::{
    alerts::Alert,
    geometry::{message_spot, nearest, Rect},
};
use slint::{ComponentHandle, ModelRc, Timer, TimerMode, VecModel};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

/// So many can wait. The oldest goes first.
const MOST: usize = 5;
/// The mouse may only be passing.
const RESTS: Duration = Duration::from_millis(200);
const LOOK: Duration = Duration::from_millis(100);
/// So many looks without the mouse close the list, so a small slip does not.
const SLIPS: u8 = 4;
const GAP: f32 = 4.0;
const WIDTH: f32 = 330.0;

/// True for the main button, false for the other one, nothing if it was only closed.
type Answered = Rc<dyn Fn(Option<bool>)>;

pub struct Message {
    pub alert: Alert,
    pub title: String,
    pub text: String,
    /// An empty one is left out.
    pub buttons: [&'static str; 2],
}

struct Waiting {
    id: u32,
    message: Message,
    until: Duration,
    then: Answered,
}

pub struct Inbox {
    me: Me<Inbox>,
    stage: Rc<Stage>,
    /// The newest first.
    all: RefCell<Vec<Waiting>>,
    last: Cell<u32>,
    window: RefCell<Option<InboxWindow>>,
    /// Those in the open list, in its order.
    shown: RefCell<Vec<u32>>,
    /// While the mouse is here, the list stays open.
    zone: Cell<Option<Rect>>,
    /// What TickLet covers together with the text beside it.
    face: Cell<Option<Rect>>,
    slips: Cell<u8>,
    soon: Timer,
    look: Timer,
}

fn around(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
    Rect::new(x, y, (a.x + a.w).max(b.x + b.w) - x, (a.y + a.h).max(b.y + b.h) - y)
}

impl Inbox {
    pub fn new(stage: Rc<Stage>) -> Rc<Self> {
        let inbox = Rc::new_cyclic(|me| Inbox {
            me: Me::new(me),
            stage,
            all: RefCell::default(),
            last: Cell::default(),
            window: RefCell::default(),
            shown: RefCell::default(),
            zone: Cell::default(),
            face: Cell::default(),
            slips: Cell::default(),
            soon: Timer::default(),
            look: Timer::default(),
        });
        inbox.stage.touched.connect(inbox.me.link(|i, ()| i.touch(None)));
        inbox
    }

    /// Keeps a message for so long. Another one that says the same is out of date.
    pub fn add(&self, message: Message, time: Duration, then: Answered) -> u32 {
        let id = self.last.get().wrapping_add(1);
        self.last.set(id);
        self.forget_old();
        {
            let mut all = self.all.borrow_mut();
            all.retain(|w| (w.message.alert, &w.message.title) != (message.alert, &message.title));
            all.insert(0, Waiting { id, message, until: clock::now() + time, then });
            all.truncate(MOST);
        }
        self.show_again();
        id
    }

    /// It was answered elsewhere.
    pub fn remove(&self, id: u32) {
        self.all.borrow_mut().retain(|w| w.id != id);
        self.show_again();
    }

    pub fn take_back(&self, a: Alert) {
        self.all.borrow_mut().retain(|w| w.message.alert != a);
        self.show_again();
    }

    /// Nobody reads them now, so those whose time is over go.
    fn forget_old(&self) {
        if self.window.borrow().is_none() {
            let now = clock::now();
            self.all.borrow_mut().retain(|w| w.until > now);
        }
    }

    /// The mouse has come to TickLet, or to the text beside it, which covers `face`.
    pub fn touch(&self, face: Option<Rect>) {
        self.forget_old();
        if self.window.borrow().is_some() || self.all.borrow().is_empty() {
            return;
        }
        self.face.set(face);
        self.soon.start(TimerMode::SingleShot, RESTS, self.me.call(Inbox::open));
    }

    fn may_open(&self) -> bool {
        let s = &self.stage;
        !(s.is_hidden() || s.sight.is_full() || s.grip.is_pressed() || s.seat.hopping.get())
    }

    fn open(&self) {
        let shape = self.stage.body.shape();
        let face = self.face.take().map_or(shape, |f| around(f, shape));
        self.forget_old();
        if self.all.borrow().is_empty() || !self.may_open() || !face.contains(window::cursor(), 0) {
            return;
        }
        let Ok(w) = window::quietly(InboxWindow::new) else { return };
        w.set_dark(self.stage.is_dark());
        let f = self.me.link(|i, (row, answer)| i.answer(row, answer));
        w.on_answered(move |row, answer| f((row, answer)));
        self.fill(&w);
        let spot = self.spot(&w);
        let shown = parts::show(&w, (spot.x, spot.y), move |_, h| {
            window::make_floating(h, false);
            window::round_corners(h);
            window::move_to(h, spot.x, spot.y);
        });
        if !shown {
            return;
        }
        pretend!(also |d| d.inbox.replace(w.as_weak()));
        self.window.replace(Some(w));
        self.zone.set(Some(around(face, spot)));
        self.slips.set(0);
        self.look.start(TimerMode::Repeated, LOOK, self.me.call(Inbox::check));
    }

    fn fill(&self, w: &InboxWindow) {
        let all = self.all.borrow();
        self.shown.replace(all.iter().map(|w| w.id).collect());
        let rows = all.iter().map(|Waiting { message: m, .. }| Told {
            name: m.title.as_str().into(),
            detail: m.text.as_str().into(),
            first: m.buttons[0].into(),
            second: m.buttons[1].into(),
        });
        w.set_all(ModelRc::new(VecModel::from(rows.collect::<Vec<_>>())));
    }

    fn spot(&self, w: &InboxWindow) -> Rect {
        let (shape, scale) = (self.stage.body.shape(), self.stage.body.scale());
        let size = [WIDTH, w.get_full_height()].map(|v| (v * scale).ceil() as i32);
        let area = nearest(shape, &window::work_areas()).unwrap_or(shape);
        message_spot(shape, (size[0], size[1]), area, (GAP * scale) as i32)
    }

    /// The open list follows what waits.
    fn show_again(&self) {
        if self.window.borrow().is_none() {
            return;
        }
        if self.all.borrow().is_empty() {
            return self.close();
        }
        if let Some(w) = self.window.borrow().as_ref() {
            self.fill(w);
            let spot = self.spot(w);
            if let Some(h) = window::handle(w.window()) {
                window::move_to(h, spot.x, spot.y);
            }
            self.zone.set(self.zone.get().map(|z| around(z, spot)));
        }
    }

    fn check(&self) {
        let inside = self.zone.get().is_some_and(|z| z.contains(window::cursor(), 0));
        self.slips.set(if inside { 0 } else { self.slips.get() + 1 });
        if self.slips.get() >= SLIPS || !self.may_open() {
            self.close();
        }
    }

    fn answer(&self, row: i32, answer: i32) {
        let id = usize::try_from(row).ok().and_then(|i| self.shown.borrow().get(i).copied());
        let found = self.all.borrow().iter().find(|w| Some(w.id) == id).map(|w| w.then.clone());
        let (Some(id), Some(then)) = (id, found) else { return };
        self.remove(id);
        then(match answer {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        });
    }

    pub fn close(&self) {
        self.soon.stop();
        self.look.stop();
        self.zone.set(None);
        if let Some(w) = self.window.take() {
            parts::close(w);
        }
        self.forget_old();
    }
}
