//! Asks once where the time on an unknown page of the browser counts. Left alone or closed, that page counts as
//! Miscellaneous and is never asked about again.

use crate::{
    parts::{self, saved::Saved},
    signal::Me,
    tracking::Tracking,
    usage::Report,
    win::{call, clock, quiet, screens, theme, window},
    QuestionWindow,
};
use countlet_core::pages::MISCELLANEOUS;
use slint::{ComponentHandle, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};
use windows::Win32::Foundation::HWND;

/// So long the page has to be in front first.
const PATIENCE: Duration = Duration::from_secs(10);
/// So long the question stays while the mouse is not on it.
const STAYS: Duration = Duration::from_secs(8);
/// So long the user sees that it was saved.
const SAVED: Duration = Duration::from_secs(1);
const LOOK: Duration = Duration::from_millis(100);
/// Below the tabs and the address of the browser, and from its right edge.
const BELOW: f32 = 96.0;
const ASIDE: f32 = 22.0;

struct Asking {
    word: String,
    browser: HWND,
    window: QuestionWindow,
    until: Cell<Duration>,
    /// The user has answered.
    answered: Cell<bool>,
}

pub struct PageQuestion {
    me: Me<PageQuestion>,
    saved: Rc<Saved>,
    tracking: Rc<Tracking>,
    /// The page in front, if nobody knows where it counts.
    front: RefCell<Option<(String, isize)>>,
    asking: RefCell<Option<Asking>>,
    wait: Timer,
    look: Timer,
}

impl PageQuestion {
    pub fn new(saved: Rc<Saved>, tracking: Rc<Tracking>) -> Rc<Self> {
        Rc::new_cyclic(|me| PageQuestion {
            me: Me::new(me),
            saved,
            tracking,
            front: RefCell::default(),
            asking: RefCell::default(),
            wait: Timer::default(),
            look: Timer::default(),
        })
    }

    /// True if it was for this.
    pub fn take(&self, r: &Report) -> bool {
        let Report::Unnamed(new) = r else { return false };
        self.front.replace(new.clone());
        self.wait.stop();
        // While the user types a name CountLet itself is in front.
        let goes_on = self.asking.borrow().as_ref().is_some_and(|a| a.answered.get() || a.window.get_naming());
        if !goes_on {
            self.leave();
        }
        if new.is_some() {
            self.wait.start(TimerMode::SingleShot, PATIENCE, self.me.call(PageQuestion::ask));
        }
        true
    }

    fn may_ask(&self) -> bool {
        let s = self.saved.settings().borrow();
        !(call::is_on() || s.is_frozen(clock::utc()) || quiet::is_on_now(&s.health))
    }

    fn ask(&self) {
        let Some((word, browser)) = self.front.borrow().clone() else { return };
        let browser = HWND(browser as *mut _);
        let Some(frame) = window::frame(browser) else { return };
        let middle = (frame.x + frame.w / 2, frame.y + frame.h / 2);
        // In full screen it comes at a later visit, and so it does while nothing may disturb.
        let is_full = screens::screen_at(middle).is_none_or(|s| s.all == frame);
        if self.asking.borrow().is_some() || is_full || !self.may_ask() {
            return;
        }
        let Ok(w) = window::quietly(QuestionWindow::new) else { return };
        let s = self.saved.settings().borrow();
        w.set_dark(theme::is_dark(s.theme));
        w.set_word(word.as_str().into());
        let places = [MISCELLANEOUS.to_owned()].into_iter().chain(s.usage.pages.categories());
        w.set_places(ModelRc::new(VecModel::from(places.map(SharedString::from).collect::<Vec<_>>())));
        drop(s);
        w.on_chosen(self.me.link(|q, i| q.choose(i)));
        w.on_typed(self.me.link(|q, text: SharedString| q.save(&text)));
        w.on_names(self.me.call(PageQuestion::start_naming));
        w.on_never(self.me.call(PageQuestion::never));
        w.on_closed(self.me.call(PageQuestion::leave));
        let shown = parts::show(&w, spot(&w, browser).unwrap_or(middle), move |w, h| {
            window::make_floating(h, false);
            if let Some((x, y)) = spot(w, browser) {
                window::move_to(h, x, y);
            }
        });
        if !shown {
            return;
        }
        pretend!(also |d| d.question.replace(w.as_weak()));
        self.asking.replace(Some(Asking { word, browser, window: w, until: Cell::new(clock::now() + STAYS), answered: Cell::default() }));
        self.look.start(TimerMode::Repeated, LOOK, self.me.call(PageQuestion::check));
    }

    fn check(&self) {
        let asking = self.asking.borrow();
        let Some(a) = asking.as_ref() else { return };
        if let (Some(h), Some((x, y))) = (window::handle(a.window.window()), spot(&a.window, a.browser)) {
            // Its width changes with the name, and the browser may move.
            window::move_to(h, x, y);
        }
        let types = a.window.get_naming() && window::ours_in_front();
        if !a.answered.get() && (a.window.get_held() || types) {
            a.until.set(clock::now() + STAYS);
        }
        let (over, may_stay) = (clock::now() >= a.until.get(), a.answered.get() || self.may_ask());
        drop(asking);
        if !may_stay {
            // It was cut short, so it may come again.
            self.close();
        } else if over {
            self.leave();
        }
    }

    fn choose(&self, i: i32) {
        let places: Vec<_> = [MISCELLANEOUS.to_owned()].into_iter().chain(self.saved.settings().borrow().usage.pages.categories()).collect();
        if let Some(name) = usize::try_from(i).ok().and_then(|i| places.get(i)) {
            self.save(name);
        }
    }

    /// Nothing happens if the text is no name.
    fn save(&self, name: &str) {
        let Some(word) = self.asking.borrow().as_ref().map(|a| a.word.clone()) else { return };
        let mut done = false;
        self.tracking.change(|u| done = u.pages.put(&word, name));
        if !done {
            return;
        }
        let asking = self.asking.borrow();
        let Some(a) = asking.as_ref() else { return };
        a.answered.set(true);
        a.until.set(clock::now() + SAVED);
        self.end_naming(a);
        let name = self.saved.settings().borrow().usage.pages.category(&word).filter(|c| !c.is_empty()).unwrap_or(MISCELLANEOUS).to_owned();
        a.window.set_places(ModelRc::new(VecModel::from(vec![SharedString::from(name)])));
        a.window.set_place(0);
        a.window.set_open(false);
        a.window.set_saved(true);
    }

    fn start_naming(&self) {
        if let Some(a) = self.asking.borrow().as_ref() {
            a.window.set_open(false);
            a.window.set_naming(true);
            if let Some(h) = window::handle(a.window.window()) {
                window::take_keyboard(h);
            }
        }
    }

    fn end_naming(&self, a: &Asking) {
        if a.window.get_naming() {
            a.window.set_naming(false);
            if window::ours_in_front() {
                window::give_back(a.browser);
            }
        }
    }

    fn never(&self) {
        self.close();
        self.tracking.change(|u| u.pages.asks = false);
    }

    /// The user has not chosen anything.
    fn leave(&self) {
        let word = self.asking.borrow().as_ref().filter(|a| !a.answered.get()).map(|a| a.word.clone());
        self.close();
        if let Some(word) = word {
            self.tracking.change(|u| u.pages.put_off(&word));
        }
    }

    fn close(&self) {
        self.look.stop();
        if let Some(a) = self.asking.take() {
            self.end_naming(&a);
            parts::close(a.window);
        }
    }
}

/// Its place in the upper right corner of what the browser shows.
fn spot(w: &QuestionWindow, browser: HWND) -> Option<(i32, i32)> {
    let f = window::frame(browser)?;
    let scale = screens::scale_at((f.x + f.w / 2, f.y + f.h / 2));
    let px = |v: f32| (v * scale).round() as i32;
    Some((f.x + f.w - px(ASIDE + w.get_full_width()), f.y + px(BELOW)))
}
