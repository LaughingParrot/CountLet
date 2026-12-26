//! What TickLet has said lately. The messages wait for a while, and the panel around TickLet lists them below it, where
//! they can be read and answered.

use super::stage::Stage;
use crate::{
    parts,
    signal::{Me, Signal},
    win::{clock, screens, window},
    InboxWindow, Told,
};
use countlet_core::{
    alerts::Alert,
    geometry::{beside_spot, nearest, Rect},
};
use slint::{ComponentHandle, ModelRc, VecModel};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

/// So many can wait. The oldest goes first.
const MOST: usize = 5;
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
    since: Duration,
    /// It stays at least so long, whatever the settings say.
    stays: Duration,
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
    /// The open panel beside which the list lies, and whether that opened upwards.
    beside: Cell<Option<(Rect, bool)>>,
    /// The user has answered the last one.
    pub answered: Signal,
}

impl Inbox {
    pub fn new(stage: Rc<Stage>) -> Rc<Self> {
        Rc::new_cyclic(|me| Inbox {
            me: Me::new(me),
            stage,
            all: RefCell::default(),
            last: Cell::default(),
            window: RefCell::default(),
            shown: RefCell::default(),
            beside: Cell::default(),
            answered: Signal::default(),
        })
    }

    /// Keeps a message, at least for as long as it `stays` where it can be seen. Another one that says the same is out of date.
    pub fn add(&self, message: Message, stays: Duration, then: Answered) -> u32 {
        let id = self.last.get().wrapping_add(1);
        self.last.set(id);
        self.forget_old();
        {
            let mut all = self.all.borrow_mut();
            all.retain(|w| !w.message.is_replaced_by(&message));
            all.insert(0, Waiting { id, message, since: clock::now(), stays, then });
            all.truncate(MOST);
        }
        self.sync();
        id
    }

    /// It was answered elsewhere.
    pub fn remove(&self, id: u32) {
        self.all.borrow_mut().retain(|w| w.id != id);
        self.sync();
    }

    pub fn take_back(&self, a: Alert) {
        self.all.borrow_mut().retain(|w| w.message.alert != a);
        self.sync();
    }

    /// Nobody reads them now, so those whose time is over go.
    fn forget_old(&self) {
        if self.beside.get().is_none() {
            let now = clock::now();
            let wanted = Duration::from_secs(self.stage.saved.settings().borrow().alerts.keep_secs.into());
            self.all.borrow_mut().retain(|w| w.since + wanted.max(w.stays) > now);
        }
    }

    /// The panel is open here, or closed. The list goes with it.
    pub fn show_beside(&self, panel: Option<(Rect, bool)>) {
        if panel.is_some() {
            self.forget_old();
        }
        if self.beside.replace(panel) != panel {
            self.sync();
        }
        self.forget_old();
    }

    /// The list is open only while there is something in it.
    fn sync(&self) {
        if self.beside.get().is_none() || self.all.borrow().is_empty() {
            if let Some(w) = self.window.take() {
                parts::close(w);
            }
        } else if self.window.borrow().is_some() {
            self.lay_out();
        } else {
            self.open();
        }
    }

    fn open(&self) {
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
        if shown {
            pretend!(also |d| d.inbox.replace(w.as_weak()));
            self.window.replace(Some(w));
        }
    }

    /// Its buttons are there while the mouse is on it. Whether it is.
    pub fn point(&self, mouse: (i32, i32)) -> bool {
        let Some(on) = self.window.borrow().as_ref().map(|w| (self.spot(w).contains(mouse, 0), w.get_open())) else { return false };
        if on.0 != on.1 {
            if let Some(w) = self.window.borrow().as_ref() {
                w.set_open(on.0);
            }
            self.lay_out();
        }
        on.0
    }

    fn fill(&self, w: &InboxWindow) {
        let all = self.all.borrow();
        self.shown.replace(all.iter().map(|w| w.id).collect());
        if let Some((panel, _)) = self.beside.get() {
            w.set_narrow(panel.w as f32 / self.stage.body.scale());
        }
        let rows = all.iter().map(|Waiting { message: m, .. }| Told {
            text: m.text.as_str().into(),
            first: m.buttons[0].into(),
            second: m.buttons[1].into(),
        });
        w.set_all(ModelRc::new(VecModel::from(rows.collect::<Vec<_>>())));
    }

    /// Below the panel or above it, with the same right edge, so that it grows to the left.
    fn spot(&self, w: &InboxWindow) -> Rect {
        let scale = self.stage.body.scale();
        let [width, height] = [w.get_full_width(), w.get_full_height()].map(|v| (v * scale).ceil() as i32);
        let (panel, upwards) = self.beside.get().unwrap_or((self.stage.body.shape(), false));
        let area = nearest(panel, &screens::work_areas()).unwrap_or(panel);
        beside_spot(panel, (width, height), area, (GAP * scale) as i32, upwards)
    }

    fn lay_out(&self) {
        let window = self.window.borrow();
        let Some(w) = window.as_ref() else { return };
        self.fill(w);
        let spot = self.spot(w);
        if let Some(h) = window::handle(w.window()) {
            window::move_to(h, spot.x, spot.y);
        }
    }

    fn answer(&self, row: i32, answer: i32) {
        let id = usize::try_from(row).ok().and_then(|i| self.shown.borrow().get(i).copied());
        let found = self.all.borrow().iter().find(|w| Some(w.id) == id).map(|w| w.then.clone());
        let (Some(id), Some(then)) = (id, found) else { return };
        self.remove(id);
        if self.all.borrow().is_empty() {
            self.answered.send(());
        }
        then(match answer {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        });
    }
}
