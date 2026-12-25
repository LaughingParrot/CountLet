//! What TickLet has said lately. The messages wait for a while, and a right click on TickLet lists them below it, where
//! they can be read and answered.

use super::stage::Stage;
use crate::{
    parts,
    signal::Me,
    win::{clock, input, screens, window},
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
/// How often to look whether the user has clicked elsewhere.
const LOOK: Duration = Duration::from_millis(30);
/// So long the mouse can be elsewhere. A click there is not always seen, for example in an app with more rights.
const FORGOTTEN: Duration = Duration::from_secs(10);
const GAP: f32 = 4.0;

/// True for the main button, false for the other one, nothing if it was only closed.
type Answered = Rc<dyn Fn(Option<bool>)>;

pub struct Message {
    pub alert: Alert,
    /// The app it is about, or nothing. A newer message about the same one takes its place.
    pub subject: String,
    pub text: String,
    /// An empty one is left out.
    pub buttons: [&'static str; 2],
}

impl Message {
    fn is_replaced_by(&self, new: &Message) -> bool {
        self.alert == new.alert && (self.text == new.text || !new.subject.is_empty() && self.subject == new.subject)
    }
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
    /// The mouse was on TickLet or the list last.
    seen: Cell<Duration>,
    look: Timer,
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
            seen: Cell::default(),
            look: Timer::default(),
        });
        inbox.stage.asked.connect(inbox.me.link(|i, ()| i.toggle()));
        inbox
    }

    /// Keeps a message for so long. Another one that says the same is out of date.
    pub fn add(&self, message: Message, time: Duration, then: Answered) -> u32 {
        let id = self.last.get().wrapping_add(1);
        self.last.set(id);
        self.forget_old();
        {
            let mut all = self.all.borrow_mut();
            all.retain(|w| !w.message.is_replaced_by(&message));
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

    /// Opens the list, or closes it.
    pub fn toggle(&self) {
        if self.window.borrow().is_some() { self.close() } else { self.open() }
    }

    fn may_open(&self) -> bool {
        let s = &self.stage;
        !(s.is_hidden() || s.sight.is_full() || s.grip.is_pressed() || s.seat.hopping.get())
    }

    fn open(&self) {
        self.forget_old();
        if !self.may_open() {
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
        self.seen.set(clock::now());
        self.look.start(TimerMode::Repeated, LOOK, self.me.call(Inbox::check));
    }

    fn fill(&self, w: &InboxWindow) {
        let all = self.all.borrow();
        self.shown.replace(all.iter().map(|w| w.id).collect());
        let rows = all.iter().map(|Waiting { message: m, .. }| Told {
            text: m.text.as_str().into(),
            first: m.buttons[0].into(),
            second: m.buttons[1].into(),
        });
        w.set_all(ModelRc::new(VecModel::from(rows.collect::<Vec<_>>())));
    }

    fn spot(&self, w: &InboxWindow) -> Rect {
        let (shape, scale) = (self.stage.body.shape(), self.stage.body.scale());
        let size = [w.get_full_width(), w.get_full_height()].map(|v| (v * scale).ceil() as i32);
        let area = nearest(shape, &screens::work_areas()).unwrap_or(shape);
        message_spot(shape, (size[0], size[1]), area, (GAP * scale) as i32)
    }

    /// The open list follows what waits.
    fn show_again(&self) {
        if self.window.borrow().is_none() {
            return;
        }
        if let Some(w) = self.window.borrow().as_ref() {
            self.fill(w);
            let spot = self.spot(w);
            if let Some(h) = window::handle(w.window()) {
                window::move_to(h, spot.x, spot.y);
            }
        }
    }

    fn check(&self) {
        let mouse = input::cursor();
        let on_list = self.window.borrow().as_ref().is_some_and(|w| self.spot(w).contains(mouse, 0));
        if on_list || self.stage.body.shape().contains(mouse, 0) {
            self.seen.set(clock::now());
        } else if input::any_button_held() || clock::now() > self.seen.get() + FORGOTTEN {
            return self.close();
        }
        if !self.may_open() {
            self.close();
        }
    }

    fn answer(&self, row: i32, answer: i32) {
        let id = usize::try_from(row).ok().and_then(|i| self.shown.borrow().get(i).copied());
        let found = self.all.borrow().iter().find(|w| Some(w.id) == id).map(|w| w.then.clone());
        let (Some(id), Some(then)) = (id, found) else { return };
        self.remove(id);
        // The last one closes it.
        if self.all.borrow().is_empty() {
            self.close();
        }
        then(match answer {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        });
    }

    pub fn close(&self) {
        self.look.stop();
        if let Some(w) = self.window.take() {
            parts::close(w);
        }
        self.forget_old();
    }
}
