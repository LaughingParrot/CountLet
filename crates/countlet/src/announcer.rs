//! The one way to tell the user something. The settings of each alert say whether it may be told, how it sounds and
//! where it appears: as a part of TickLet, as a small pill, as a card, or in the notification centre of Windows.

use crate::{
    parts::{
        card::Card,
        pill::{At, Pill, Words},
        sounds::Sounds,
    },
    signal::Me,
    widget::{stage::Stage, tail::Tail},
    win::{clock, quiet, toast, window},
};
use countlet_core::{
    alerts::{way_now, Alert, Can, Look, Way},
    engine::{Action, Event},
    status::short_length,
};
use slint::{Timer, TimerMode};
use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    rc::Rc,
    time::Duration,
};
use windows::Win32::Foundation::HWND;

/// While another card is open.
const NEXT_CARD: Duration = Duration::from_secs(10);

/// True for the main button, false for the other one, nothing if the user only closed it.
type Answered = Rc<dyn Fn(Option<bool>)>;

/// What there is to say.
#[derive(Debug, Clone)]
pub struct Telling {
    pub alert: Alert,
    pub title: String,
    pub text: String,
    /// For a pill: a word in a quieter colour, and the rest.
    pub short: [String; 2],
    /// The buttons. An empty one is left out. Without any there is nothing to answer.
    pub first: &'static str,
    pub main: &'static str,
}

impl Telling {
    pub fn new(alert: Alert, [title, text]: [String; 2], [first, main]: [&'static str; 2]) -> Self {
        let short = [String::new(), title.clone()];
        Telling { alert, title, text, short, first, main }
    }

    pub fn with_short(self, word: &str, text: String) -> Self {
        Telling { short: [word.into(), text], ..self }
    }

    fn asks(&self) -> bool {
        !(self.first.is_empty() && self.main.is_empty())
    }

    /// As one text, for TickLet: the whole, and only what matters most.
    fn in_one(&self) -> [String; 2] {
        let [word, text] = &self.short;
        [if word.is_empty() { text.clone() } else { format!("{word} {text}") }, text.clone()]
    }
}

pub struct Announcer {
    me: Me<Announcer>,
    stage: Rc<Stage>,
    sounds: Rc<Sounds>,
    card: Rc<Card>,
    pill: Rc<Pill>,
    tail: Rc<Tail>,
    /// What to do when a note in the notification centre is answered.
    said: RefCell<HashMap<&'static str, Answered>>,
    /// They wait for the open card.
    waiting: RefCell<VecDeque<(Telling, Duration, Answered)>>,
    next: Timer,
}

impl Announcer {
    pub fn new(stage: Rc<Stage>, sounds: Rc<Sounds>) -> Rc<Self> {
        Rc::new_cyclic(|me| Announcer {
            me: Me::new(me),
            tail: Tail::new(stage.clone()),
            stage,
            sounds,
            card: Rc::default(),
            pill: Rc::default(),
            said: RefCell::default(),
            waiting: RefCell::default(),
            next: Timer::default(),
        })
    }

    fn look(&self, a: Alert) -> Look {
        self.stage.saved.settings().borrow().alerts.of(a).clone()
    }

    /// Whether the user wants no alerts now, not even this one.
    pub fn is_held(&self, a: Alert) -> bool {
        let s = self.stage.saved.settings().borrow();
        !s.alerts.of(a).in_quiet && quiet::is_on_now(&s.health)
    }

    /// Tells it in the way that belongs to its alert. `over` is the app it is about; without one it is the app in
    /// front. `then` gets true for the last button, the main one, and nothing if it was closed without a choice. It is
    /// not called at all if nobody does anything.
    pub fn tell(&self, t: Telling, over: Option<HWND>, then: impl Fn(Option<bool>) + 'static) {
        let wanted = {
            let s = self.stage.saved.settings().borrow();
            s.has_alert(t.alert) && !s.is_frozen(clock::utc())
        };
        if !wanted {
            return;
        }
        self.sounds.ring(t.alert, None);
        self.show(t, over, None, Rc::new(then));
    }

    /// Only the sound of an alert.
    pub fn ring(&self, a: Alert) {
        if self.stage.saved.settings().borrow().has_alert(a) {
            self.sounds.ring(a, None);
        }
    }

    /// The same without its sound, and also if the alert is turned off. `time` is for a card that must stay longer.
    pub fn show(&self, t: Telling, over: Option<HWND>, time: Option<Duration>, then: Answered) {
        let look = self.look(t.alert);
        let stays = time.unwrap_or(Duration::from_secs(look.stays_secs.into()));
        // TickLet looks for itself whether it has room.
        let way = way_now(look.way, Can { ticklet: true, windows: toast::is_ready() });
        match way {
            Way::TickLet if self.grow(&t, stays, &then) => {}
            Way::TickLet | Way::Pill => self.show_pill(t, over, stays, then),
            Way::Banner => self.show_later_card(t, stays, then),
            Way::Windows => {
                let note = toast::Note {
                    tag: t.alert.tag(),
                    title: &t.title,
                    text: &t.text,
                    buttons: [t.first, t.main],
                    silent: !look.pop_up,
                };
                if toast::show(&note).is_ok() {
                    self.said.borrow_mut().insert(t.alert.tag(), then);
                } else {
                    self.show_later_card(t, stays, then);
                }
            }
        }
    }

    // ---- Small ones ----

    /// A pill has no room for buttons. A click on it opens the card that has them.
    fn opens_card(&self, t: &Telling, then: &Answered) -> impl Fn() + 'static {
        let (t, then) = (t.clone(), then.clone());
        self.me.call(move |a| {
            if t.asks() {
                a.show_later_card(t.clone(), Duration::from_secs(20), then.clone());
            } else {
                then(None);
            }
        })
    }

    fn grow(&self, t: &Telling, stays: Duration, then: &Answered) -> bool {
        let [long, short] = t.in_one();
        let grown = self.tail.say(&long, &short, stays, self.opens_card(t, then));
        if grown {
            self.pill.close();
        }
        grown
    }

    fn show_pill(&self, t: Telling, over: Option<HWND>, stays: Duration, then: Answered) {
        let place = self.stage.saved.settings().borrow().alerts.place;
        let ticklet = (!self.stage.is_hidden()).then(|| self.stage.body.shape());
        let app = over.unwrap_or_else(window::front_window);
        // Without an app it lies beside TickLet, or where that would be.
        let wanted = [At::Near { app, place, ticklet }, At::Beside(self.stage.body.shape())];
        let [word, text] = &t.short;
        let dark = self.stage.is_dark();
        wanted.into_iter().any(|at| {
            let clicked = self.opens_card(&t, &then);
            self.pill.show(Words { word, text }, at, stays, dark, clicked)
        });
    }

    /// What it was about is not in front any more.
    pub fn close_pill(&self) {
        self.pill.close();
        self.tail.close();
    }

    // ---- The card ----

    fn show_later_card(&self, t: Telling, stays: Duration, then: Answered) {
        if self.has_card() {
            // One that is about the same is out of date.
            let mut waiting = self.waiting.borrow_mut();
            waiting.retain(|(w, ..)| w.alert != t.alert);
            waiting.push_back((t, stays, then));
            drop(waiting);
            return self.wait_for_card();
        }
        self.show_card([&t.title, &t.text, t.first, t.main], stays, move |answer| then(answer));
    }

    fn wait_for_card(&self) {
        self.next.start(TimerMode::SingleShot, NEXT_CARD, self.me.call(|a| {
            if a.has_card() {
                return a.wait_for_card();
            }
            let next = a.waiting.borrow_mut().pop_front();
            if let Some((t, stays, then)) = next {
                a.show_later_card(t, stays, then);
            }
            if !a.waiting.borrow().is_empty() {
                a.wait_for_card();
            }
        }));
    }

    pub fn show_card(&self, texts: [&str; 4], time: Duration, then: impl Fn(Option<bool>) + 'static) {
        // Over a film on its screen, otherwise on the main screen, above the taskbar.
        let full = self.stage.sight.full(|f| f.screen);
        let screen = full.or_else(|| window::work_areas().first().copied()).unwrap_or(self.stage.body.shape());
        self.card.show(texts, self.stage.is_dark(), screen, time, then);
    }

    pub fn has_card(&self) -> bool {
        self.card.is_open()
    }

    pub fn close_card(&self) {
        self.card.close();
    }

    // ---- Windows ----

    /// Windows tells what was done with a note.
    pub fn answered(&self, a: toast::Answer) {
        if a.chosen == toast::CLOSED {
            // A button may be told a moment later.
            let then = self.said.borrow().get(a.tag.as_str()).cloned();
            return then.into_iter().for_each(|then| then(None));
        }
        let Some((tag, then)) = self.said.borrow_mut().remove_entry(a.tag.as_str()) else { return };
        // A click on the note itself opens what it is about, if there is something.
        match a.chosen {
            0 => then(Some(false)),
            1 => then(Some(true)),
            _ if [Alert::Failure, Alert::Browser].iter().any(|a| a.tag() == tag) => then(Some(true)),
            _ => then(None),
        }
    }

    // ---- The timer ----

    /// The timer has ended, or the stopwatch has reached an interval. TickLet itself shows that, so there is more to
    /// see only if the user wants it elsewhere or TickLet is out of sight.
    pub fn time_told(&self, e: Event) {
        let alert = match e {
            Event::TimeUp => Alert::TimeUp,
            Event::Interval => Alert::Interval,
            Event::AlertOver => return,
        };
        let (on, look) = (self.stage.saved.settings().borrow().has_alert(alert), self.look(alert));
        if !on || self.is_held(alert) {
            return;
        }
        let timing = &self.stage.timing;
        self.sounds.ring(alert, Some(timing.alert_length()));
        let hidden = self.stage.is_hidden();
        if look.way == Way::TickLet && !hidden {
            return;
        }
        if alert == Alert::Interval {
            let every = short_length(self.stage.saved.settings().borrow().stopwatch_every_secs);
            let t = Telling::new(alert, [format!("Another {every} on the stopwatch"), String::new()], ["", ""]);
            return self.show_pill_or_way(t, look.way);
        }
        let length = short_length(timing.run_secs());
        let t = Telling::new(alert, [format!("Time is up: {length} timer"), String::new()], ["", "Start again"])
            .with_short("Time is up:", length);
        let again = Rc::new(self.me.link(|a: &Announcer, again| {
            if again == Some(true) {
                a.stage.timing.act(Action::Start);
            }
        }));
        if look.way != Way::TickLet {
            return self.show(t, None, None, again);
        }
        // Nobody can see TickLet, so the card says it.
        let stays = Duration::from_secs(look.stays_secs.into());
        self.show_card([&t.title, "", "", t.main], stays, move |answer| again(answer));
        self.card.keep_if_missed(t.title, format!("It ended at {}.", clock::text_at(clock::utc())));
    }

    fn show_pill_or_way(&self, t: Telling, way: Way) {
        let nothing: Answered = Rc::new(|_| {});
        if way == Way::TickLet {
            let stays = Duration::from_secs(self.look(t.alert).stays_secs.into());
            return self.show_pill(t, None, stays, nothing);
        }
        self.show(t, None, None, nothing);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_for_ticklet_can_be_shortened() {
        let t = Telling::new(Alert::Spent, ["T".into(), "D".into()], ["", ""]);
        assert_eq!(t.in_one(), ["T", "T"]);
        assert!(!t.asks());
        let t = Telling { main: "OK", ..t }.with_short("Spent", "1 h".into());
        assert_eq!(t.in_one(), ["Spent 1 h", "1 h"]);
        assert!(t.asks());
    }
}
