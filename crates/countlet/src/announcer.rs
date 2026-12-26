//! The one way to tell the user something. The settings of each alert say whether it may be told, how it sounds and
//! where it appears: as a part of TickLet, as a small pill, as a card, or in the notification centre of Windows.
//! Except for Windows, which has a list of its own, there is one message at a time.

use crate::{
    diag,
    parts::{
        card::Card,
        note,
        pill::{At, Pill},
        sounds::Sounds,
    },
    signal::Me,
    NoteText,
    widget::{inbox::{Inbox, Message as Kept}, stage::Stage, tail::Tail},
    win::{clock, quiet, shell, toast, screens, window},
};
use countlet_core::{
    alerts::{way_now, Alert, Can, Look, Way},
    call::CallNotice,
    countdown::Countdown,
    engine::{Action, Event},
    log::Deed,
    note::{Brief, Sign},
    queue::{Item, Queue, Stay, Step},
    spots::Place,
    status::short_length,
};
use slint::{Timer, TimerMode};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    rc::Rc,
    time::Duration,
};
use windows::Win32::Foundation::HWND;

/// How often to look whether the next message may come.
const LOOK: Duration = Duration::from_millis(100);
/// While a countdown runs, whose button moves.
const COUNT: Duration = Duration::from_millis(33);
/// So long a notice in a call can be seen.
const IN_CALL: Duration = Duration::from_secs(8);
/// Another message may take the place of one with a time of its own after this.
const LEAST: Duration = Duration::from_secs(5);
/// So long a message that was missed stays in the list of Windows, and one that was sent there.
const MISSED: Duration = Duration::from_secs(3600);
const SENT: Duration = Duration::from_secs(12 * 3600);

/// True for the main button, false for the other one, nothing if the user only closed it.
type Answered = Rc<dyn Fn(Option<bool>)>;

/// What there is to say.
#[derive(Debug, Clone)]
pub struct Telling {
    pub alert: Alert,
    pub title: String,
    pub text: String,
    /// The same for TickLet and the pill.
    pub brief: Brief,
    /// The buttons. An empty one is left out. Without any there is nothing to answer.
    pub first: &'static str,
    pub main: &'static str,
    /// The app or website it is about, if there can be several. A newer message about the same one replaces it.
    pub subject: String,
}

impl Telling {
    pub fn new(alert: Alert, [title, text]: [String; 2], [first, main]: [&'static str; 2]) -> Self {
        let brief = Brief::new(alert, title.as_str(), "");
        Telling { alert, title, text, brief, first, main, subject: String::new() }
    }

    pub fn with_brief(self, brief: Brief) -> Self {
        Telling { brief, ..self }
    }

    pub fn about(self, subject: &str) -> Self {
        Telling { subject: subject.into(), ..self }
    }

    fn asks(&self) -> bool {
        !(self.first.is_empty() && self.main.is_empty())
    }

    /// The name of its note in Windows. It says nothing about the app.
    fn tag(&self) -> String {
        if self.subject.is_empty() {
            return self.alert.tag().into();
        }
        let mut h = DefaultHasher::new();
        self.subject.hash(&mut h);
        format!("{}-{:x}", self.alert.tag(), h.finish())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum About {
    This(Alert, String),
    /// Something that only shows what an alert looks like.
    Example,
}

/// A message on its way, until it is answered or forgotten.
struct Message {
    telling: Telling,
    over: Option<HWND>,
    then: Answered,
    /// It can be heard when it comes, once.
    loud: Cell<bool>,
    /// It belongs to an alert that the user may turn off.
    wanted: bool,
    /// Nothing has really happened.
    example: bool,
    /// How it appears, if that is not what the user has chosen.
    way: Cell<Option<Way>>,
    /// It has a time of its own.
    timed: bool,
    /// Something begins at its end. The first button says no.
    counts: Option<Countdown>,
    /// What to say in the list of Windows instead, if nobody has seen it.
    missed: Option<[String; 2]>,
    /// Its place in the list of TickLet.
    kept: Cell<Option<u32>>,
    done: Cell<bool>,
}

impl Message {
    fn new(telling: Telling, then: Answered) -> Self {
        Message {
            telling,
            over: None,
            then,
            loud: Cell::default(),
            wanted: false,
            example: false,
            way: Cell::default(),
            timed: false,
            counts: None,
            missed: None,
            kept: Cell::default(),
            done: Cell::default(),
        }
    }

    fn about(&self) -> About {
        if self.example { About::Example } else { About::This(self.telling.alert, self.telling.subject.clone()) }
    }

    /// The name of its note in Windows. One that is only an example never takes the place of a real one.
    fn tag(&self) -> String {
        if self.example { "example".into() } else { self.telling.tag() }
    }

    fn left(&self, still: bool) -> Option<note::Left> {
        let (c, now) = (self.counts?, clock::now());
        Some(note::Left { text: c.text(now), part: c.part(now, still) })
    }

    fn note(&self, still: bool) -> NoteText {
        let t = &self.telling;
        note::text(&t.brief, [t.first, t.main], self.left(still).as_ref())
    }

    fn title(&self, left: Option<&note::Left>) -> String {
        left.map_or_else(|| self.telling.title.clone(), |l| format!("{} {}", self.telling.title, l.text))
    }
}

/// Everything the user can choose about how a message looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Style {
    way: Way,
    place: Place,
    fitting: countlet_core::alerts::Fitting,
    dark: bool,
}

pub struct Announcer {
    me: Me<Announcer>,
    stage: Rc<Stage>,
    sounds: Rc<Sounds>,
    queue: RefCell<Queue<About, Rc<Message>>>,
    look: Timer,
    /// How the message that can be seen was shown.
    style: Cell<Option<Style>>,
    card: Rc<Card>,
    pill: Rc<Pill>,
    tail: Rc<Tail>,
    inbox: Rc<Inbox>,
    /// The notes in the notification centre, by their names there.
    sent: RefCell<HashMap<String, Rc<Message>>>,
    /// The part of the button that was drawn last.
    drawn: Cell<f32>,
    /// TickLet itself has shown that time is up, and it has not been seen to yet.
    on_ticklet: Cell<bool>,
}

impl Announcer {
    pub fn new(stage: Rc<Stage>, sounds: Rc<Sounds>) -> Rc<Self> {
        let (tail, inbox) = (Tail::new(stage.clone()), Inbox::new(stage.clone()));
        // A right click on what TickLet says is one on TickLet.
        let asked = stage.clone();
        tail.asked.connect(move |()| asked.asked.send(()));
        Rc::new_cyclic(|me| Announcer {
            me: Me::new(me),
            stage,
            sounds,
            queue: RefCell::default(),
            look: Timer::default(),
            style: Cell::default(),
            card: Rc::default(),
            pill: Rc::default(),
            tail,
            inbox,
            sent: RefCell::default(),
            drawn: Cell::default(),
            on_ticklet: Cell::default(),
        })
    }

    // ---- What there is to tell ----

    fn setting(&self, a: Alert) -> Look {
        self.stage.saved.settings().borrow().alerts.of(a).clone()
    }

    fn is_wanted(&self, a: Alert) -> bool {
        let s = self.stage.saved.settings().borrow();
        s.has_alert(a) && !s.is_frozen(clock::utc())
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
        if self.is_wanted(t.alert) {
            let stay = self.setting(t.alert).stay();
            self.post(Message { over, loud: Cell::new(true), wanted: true, ..Message::new(t, Rc::new(then)) }, stay, None);
        }
    }

    /// A question that comes also if its alert is turned off, for this time and without a sound.
    pub fn ask(&self, t: Telling, time: Duration, then: impl Fn(Option<bool>) + 'static) {
        let stay = Stay { least: LEAST.min(time), most: time };
        self.post(Message { timed: true, ..Message::new(t, Rc::new(then)) }, stay, None);
    }

    /// Something begins at the end of the countdown, unless the user says no with the first button. The title and the
    /// line are followed by the time. One about the same that runs already goes on without a sound, and so does one that
    /// was `told` in another way.
    pub fn count_down(&self, t: Telling, c: Countdown, told: bool, then: impl Fn(Option<bool>) + 'static) {
        let known = told || self.queue.borrow().all().any(|m| m.counts.is_some() && m.telling.alert == t.alert && m.telling.subject == t.subject);
        let loud = Cell::new(!known && self.is_wanted(t.alert));
        let m = Message { timed: true, loud, counts: Some(c), ..Message::new(t, Rc::new(then)) };
        self.post(m, Stay::just(c.long), Some(c.end));
    }

    /// Nothing begins any more.
    pub fn end_countdown(&self, a: Alert) {
        self.forget(|m| m.counts.is_some() && !m.example && m.telling.alert == a);
    }

    pub fn is_counting(&self) -> bool {
        self.queue.borrow().all().any(|m| m.counts.is_some() && !m.example)
    }

    /// What a countdown would look like.
    pub fn show_countdown(&self, t: Telling, long: Duration) {
        let c = Countdown::new(clock::now(), long);
        let m = Message { example: true, timed: true, counts: Some(c), ..Message::new(t, Rc::new(|_| {})) };
        self.post(m, Stay::just(long), Some(c.end));
    }

    /// What waits for the end of a call. It comes where the user wants the reminder it is about.
    pub fn tell_in_call(&self, n: CallNotice) {
        let alert = if n.is_about_break() { Alert::Break } else { Alert::Limit };
        if self.is_wanted(alert) {
            let [line, more] = n.texts();
            let brief = Brief { sign: Sign::Call, ..Brief::new(alert, line, more) }.good();
            let t = Telling::new(alert, n.texts(), ["", ""]).with_brief(brief).about("call");
            self.post(Message { timed: true, ..Message::new(t, Rc::new(|_| {})) }, Stay::just(IN_CALL), None);
        }
    }

    /// Only the sound of an alert.
    pub fn ring(&self, a: Alert) {
        if self.stage.saved.settings().borrow().has_alert(a) {
            self.sounds.ring(a);
        }
    }

    /// Shows for a moment what this would look like, in this way or as the user has chosen. Nothing comes of it.
    pub fn show_example(&self, t: Telling, way: Option<Way>) {
        let stay = self.setting(t.alert).stay();
        let m = Message { example: true, way: Cell::new(way), ..Message::new(t, Rc::new(|_| {})) };
        self.post(m, stay, None);
    }

    fn post(&self, m: Message, stay: Stay, until: Option<Duration>) {
        let m = Rc::new(m);
        match self.way(&m) {
            Way::Windows => {
                if m.loud.take() {
                    self.sounds.ring(m.telling.alert);
                }
                if self.send(&m) {
                    return;
                }
                m.way.set(Some(Way::Banner));
            }
            // The button of a countdown is there without asking.
            Way::TickLet if m.counts.is_none() => self.keep(&m, stay.most),
            _ => {}
        }
        let urgent = until.is_some() || m.telling.alert == Alert::TimeUp;
        self.queue.borrow_mut().add(Item { about: m.about(), urgent, stay, until, what: m });
        self.step();
    }

    // ---- One after the other ----

    fn step(&self) {
        loop {
            let in_the_way = if self.now().is_some() { self.is_looked_at() } else { self.is_asking() };
            let step = self.queue.borrow_mut().step(clock::now(), in_the_way);
            match step {
                Step::Show(m) => {
                    if m.loud.take() {
                        self.sounds.ring(m.telling.alert);
                    }
                    self.display(&m);
                }
                Step::Leave(m) => {
                    self.clear();
                    self.miss(&m);
                }
                Step::Nothing => break,
            }
        }
        // TickLet was hidden while it had something to say.
        if self.style.get().is_some_and(|s| s.way == Way::TickLet) && self.stage.is_hidden() {
            self.show_again();
        }
        let counts = self.count();
        if self.queue.borrow().is_empty() {
            return self.look.stop();
        }
        let wait = if counts && shell::animations() { COUNT } else { LOOK };
        if !self.look.running() || self.look.interval() != wait {
            self.look.start(TimerMode::Repeated, wait, self.me.call(Announcer::step));
        }
    }

    /// Draws the countdown that can be seen, if it is one.
    fn count(&self) -> bool {
        let (Some(m), Some(style)) = (self.now(), self.style.get()) else { return false };
        let still = !shell::animations();
        let Some(left) = m.left(still) else { return false };
        if self.drawn.replace(left.part) != left.part {
            match style.way {
                Way::TickLet => self.tail.count(m.note(still)),
                Way::Pill => self.pill.count(m.note(still)),
                Way::Banner | Way::Windows => self.card.count(&m.title(Some(&left)), left.part),
            }
        }
        true
    }

    fn now(&self) -> Option<Rc<Message>> {
        self.queue.borrow().now().cloned()
    }

    fn is_looked_at(&self) -> bool {
        self.tail.is_held() || self.pill.is_held() || self.card.is_held()
    }

    fn way(&self, m: &Message) -> Way {
        let usual = || {
            let look = self.setting(m.telling.alert);
            if m.counts.is_some() { look.countdown_way() } else { look.way }
        };
        let chosen = m.way.get().unwrap_or_else(usual);
        way_now(chosen, Can { ticklet: !self.stage.is_hidden(), windows: toast::is_ready() })
    }

    fn style_of(&self, m: &Message) -> Style {
        let s = self.stage.saved.settings().borrow();
        Style { way: self.way(m), place: s.alerts.place, fitting: s.alerts.fitting, dark: self.stage.is_dark() }
    }

    fn display(&self, m: &Rc<Message>) {
        diag::did(Deed::Alerted);
        let style = self.style_of(m);
        self.style.set(Some(style));
        match style.way {
            Way::TickLet if self.say(m) => {
                self.pill.close();
                self.close_card();
            }
            Way::TickLet | Way::Pill => {
                // TickLet has no room for it.
                self.style.set(Some(Style { way: Way::Pill, ..style }));
                self.tail.close();
                self.close_card();
                self.show_pill(m);
            }
            Way::Banner | Way::Windows => {
                self.tail.close();
                self.pill.close();
                self.show_card(m);
            }
        }
    }

    /// In the way that belongs to it now, without its sound.
    fn show_again(&self) {
        if let Some(m) = self.now() {
            self.display(&m);
        }
    }

    /// Nothing of it stays on the screen.
    fn clear(&self) {
        if self.style.take().is_some() {
            self.tail.close();
            self.pill.close();
            self.card.close();
        }
    }

    /// It has left, and nobody has answered. It can still be answered in the list of Windows, where it says nothing.
    fn miss(&self, m: &Rc<Message>) {
        let late = m.example || m.timed || m.kept.get().is_some() || !m.telling.asks();
        if !late && !self.send_quietly(m) {
            self.keep(m, Duration::ZERO);
        }
    }

    /// The user has answered, here or there. That counts once.
    fn answer(&self, m: &Rc<Message>, answer: Option<bool>) {
        if m.done.replace(true) {
            return;
        }
        self.forget(|o| Rc::ptr_eq(o, m));
        m.kept.take().into_iter().for_each(|id| self.inbox.remove(id));
        (m.then)(answer);
        self.step();
    }

    /// Takes messages back wherever they are, with their sounds.
    fn forget(&self, gone: impl Fn(&Rc<Message>) -> bool) {
        let now = self.now().filter(|m| gone(m));
        let queued: Vec<_> = self.queue.borrow().all().filter(|m| gone(m)).cloned().collect();
        self.queue.borrow_mut().remove(clock::now(), &gone);
        if now.is_some() {
            self.clear();
        }
        let sent: Vec<_> = self.sent.borrow().iter().filter(|(_, m)| gone(m)).map(|(t, m)| (t.clone(), m.clone())).collect();
        for (tag, _) in &sent {
            self.sent.borrow_mut().remove(tag);
            toast::take_back(tag);
        }
        for m in queued.iter().chain(sent.iter().map(|(_, m)| m)) {
            self.sounds.end(m.telling.alert);
            m.kept.take().into_iter().for_each(|id| self.inbox.remove(id));
        }
    }

    /// The alert is out of date, wherever it is shown.
    pub fn take_back(&self, a: Alert) {
        self.forget(|m| m.telling.alert == a);
        self.inbox.take_back(a);
    }

    /// Only what this alert says about this.
    pub fn take_back_about(&self, a: Alert, subject: &str) {
        self.forget(|m| !m.example && m.telling.alert == a && m.telling.subject == subject);
    }

    /// What this alert says about anything else than these.
    pub fn take_back_others(&self, a: Alert, subjects: &[String]) {
        self.forget(|m| {
            let about = &m.telling.subject;
            !m.example && m.counts.is_none() && m.telling.alert == a && !about.is_empty() && about != "call" && !subjects.contains(about)
        });
    }

    /// The app that the user has spent time in is not in front any more.
    pub fn app_is_left(&self) {
        let is_shown = |m: &Rc<Message>| m.telling.alert == Alert::Spent && !m.example;
        let sounds = self.now().is_some_and(|m| is_shown(&m));
        if sounds {
            self.clear();
        }
        self.queue.borrow_mut().remove(clock::now(), is_shown);
    }

    /// Whether this alert can be seen just now or is about to.
    pub fn is_live(&self, a: Alert) -> bool {
        self.queue.borrow().all().any(|m| m.telling.alert == a)
    }

    /// The settings are different. What can be seen now follows at once.
    pub fn restyle(&self) {
        let times = |m: &Rc<Message>| (!m.timed).then(|| self.setting(m.telling.alert).stay());
        self.queue.borrow_mut().restay(times);
        self.forget(|m| m.wanted && !self.is_wanted(m.telling.alert));
        if let Some(m) = self.now() {
            let style = self.style_of(&m);
            if style.way == Way::Windows && self.send_quietly(&m) {
                self.queue.borrow_mut().remove(clock::now(), |o| Rc::ptr_eq(o, &m));
                self.clear();
            } else if self.style.get() != Some(style) {
                self.display(&m);
            }
        } else {
            // The question about full screen.
            self.card.set_dark(self.stage.is_dark());
        }
        if self.on_ticklet.get() && self.setting(Alert::TimeUp).way != Way::TickLet {
            self.on_ticklet.set(false);
            self.tell_time_up(false);
        }
        self.step();
    }

    // ---- Beside TickLet and in the pill ----

    fn answers(&self, m: &Rc<Message>) -> Answered {
        let m = m.clone();
        Rc::new(self.me.link(move |a: &Announcer, answer| a.answer(&m, answer)))
    }

    /// It also waits in the list of TickLet, at least for as long as it can be seen.
    fn keep(&self, m: &Rc<Message>, stays: Duration) {
        let t = &m.telling;
        let kept = Kept { alert: t.alert, subject: t.subject.clone(), text: t.brief.in_one(), buttons: [t.first, t.main] };
        m.kept.set(Some(self.inbox.add(kept, stays, self.answers(m))));
    }

    pub fn inbox(&self) -> Rc<Inbox> {
        self.inbox.clone()
    }

    /// TickLet says it. False if it is out of sight.
    fn say(&self, m: &Rc<Message>) -> bool {
        self.tail.say(m.note(!shell::animations()), &m.telling.brief.time, self.answers(m))
    }

    fn show_pill(&self, m: &Rc<Message>) {
        let place = self.stage.saved.settings().borrow().alerts.place;
        let ticklet = (!self.stage.is_hidden()).then(|| self.stage.body.shape());
        let app = m.over.unwrap_or_else(window::front_window);
        // Without an app it lies beside TickLet, or where that would be.
        let wanted = [At::Near { app, place, ticklet }, At::Beside(self.stage.body.shape())];
        let (dark, still) = (self.stage.is_dark(), !shell::animations());
        wanted.into_iter().any(|at| self.pill.show(m.note(still), at, dark, self.answers(m)));
    }

    // ---- The card ----

    fn show_card(&self, m: &Rc<Message>) {
        let t = &m.telling;
        let then = self.answers(m);
        let left = m.left(!shell::animations());
        let part = left.as_ref().map(|l| (l.part, t.alert == Alert::Limit));
        self.open_card([&m.title(left.as_ref()), &t.text, t.first, t.main], part, None, move |answer| then(answer));
    }

    /// `time` is for a card that belongs to no alert. The others leave when their time comes.
    fn open_card(&self, texts: [&str; 4], left: Option<(f32, bool)>, time: Option<Duration>, then: impl Fn(Option<bool>) + 'static) {
        // Over a film on its screen, otherwise on the main screen, above the taskbar.
        let full = self.stage.sight.full(|f| f.screen);
        let screen = full.or_else(|| screens::work_areas().first().copied()).unwrap_or(self.stage.body.shape());
        self.card.show(texts, self.stage.is_dark(), left, screen, time, then);
    }

    /// A question about full screen, which is no alert. The others wait until it is gone.
    pub fn show_question(&self, texts: [&str; 4], time: Duration, then: impl Fn(Option<bool>) + 'static) {
        self.open_card(texts, None, Some(time), then);
    }

    pub fn close_question(&self) {
        if self.now().is_none() {
            self.card.close();
        }
    }

    /// The question about full screen is open.
    pub fn is_asking(&self) -> bool {
        // Without a style, the card is not that of a message.
        self.style.get().is_none() && self.card.is_open()
    }

    pub fn has_card(&self) -> bool {
        self.card.is_open()
    }

    fn close_card(&self) {
        self.card.close();
    }

    // ---- Windows ----

    fn send(&self, m: &Rc<Message>) -> bool {
        let pop_up = self.setting(m.telling.alert).pop_up;
        self.give_to_windows(m, [&m.telling.title, &m.telling.text], !pop_up, SENT)
    }

    fn send_quietly(&self, m: &Rc<Message>) -> bool {
        let [title, text] = m.missed.clone().unwrap_or_else(|| [m.telling.title.clone(), m.telling.text.clone()]);
        toast::is_ready() && !toast::is_blocked() && self.give_to_windows(m, [&title, &text], true, MISSED)
    }

    fn give_to_windows(&self, m: &Rc<Message>, [title, text]: [&str; 2], silent: bool, lasts: Duration) -> bool {
        let tag = m.tag();
        let note = toast::Note { tag: &tag, title, text, buttons: [m.telling.first, m.telling.main], silent, lasts };
        let sent = toast::show(&note).is_ok();
        if sent {
            self.sent.borrow_mut().insert(tag, m.clone());
        }
        sent
    }

    /// Whether it goes to the notification centre. Windows closes a note there by itself, so that is no answer.
    pub fn is_for_windows(&self, a: Alert) -> bool {
        way_now(self.setting(a).way, Can { ticklet: true, windows: toast::is_ready() }) == Way::Windows
    }

    /// Windows tells what was done with a note.
    pub fn answered(&self, a: toast::Answer) {
        let Some(m) = self.sent.borrow().get(&a.tag).cloned() else { return };
        match a.chosen {
            // A button may be told a moment later.
            toast::CLOSED => (m.then)(None),
            0 => self.answer(&m, Some(false)),
            1 => self.answer(&m, Some(true)),
            // A click on the note itself opens what it is about.
            _ if matches!(m.telling.alert, Alert::Failure | Alert::Browser) => self.answer(&m, Some(true)),
            _ if m.telling.asks() && !m.done.get() => self.ask_again(&m),
            _ => self.answer(&m, None),
        }
    }

    /// The user looks at a note in the list of Windows and has not chosen yet. Windows has removed it, so the question
    /// comes as a card.
    fn ask_again(&self, m: &Rc<Message>) {
        self.sent.borrow_mut().retain(|_, o| !Rc::ptr_eq(o, m));
        m.way.set(Some(Way::Banner));
        let stay = self.setting(m.telling.alert).stay();
        self.queue.borrow_mut().add(Item { about: m.about(), urgent: true, stay, until: None, what: m.clone() });
        self.step();
    }

    // ---- The timer ----

    /// The user has started, stopped or changed the timer, so a question about its end is out of date.
    pub fn timer_is_used(&self) {
        self.on_ticklet.set(false);
        self.forget(|m| m.telling.alert == Alert::TimeUp && !m.example);
    }

    /// The timer has ended, or the stopwatch has reached an interval. TickLet itself shows that, so there is more to
    /// see only if the user wants it elsewhere or TickLet is out of sight.
    pub fn time_told(&self, e: Event) {
        let alert = match e {
            Event::TimeUp => Alert::TimeUp,
            Event::Interval => Alert::Interval,
            Event::AlertOver => return,
        };
        if !self.stage.saved.settings().borrow().has_alert(alert) || self.is_held(alert) {
            return;
        }
        // It rings now, also if its message must wait for another one.
        self.sounds.ring(alert);
        let own = self.setting(alert).way == Way::TickLet;
        if own && !self.stage.is_hidden() {
            return self.on_ticklet.set(alert == Alert::TimeUp);
        }
        if alert == Alert::Interval {
            let stay = self.setting(alert).stay();
            let every = short_length(self.stage.saved.settings().borrow().stopwatch_every_secs);
            let t = Telling::new(alert, [format!("Another {every} on the stopwatch"), String::new()], ["", ""])
                .with_brief(Brief::new(alert, format!("Another {every}"), ""));
            let way = Cell::new(own.then_some(Way::Pill));
            return self.post(Message { way, wanted: true, ..Message::new(t, Rc::new(|_| {})) }, stay, None);
        }
        self.tell_time_up(own);
    }

    /// `hidden` is whether TickLet would show it, if it could be seen.
    fn tell_time_up(&self, hidden: bool) {
        let alert = Alert::TimeUp;
        let stay = self.setting(alert).stay();
        let timing = &self.stage.timing;
        let length = short_length(timing.run_secs());
        // The next run begins by itself, so there is only that to prevent.
        let repeats = timing.will_repeat();
        let title = format!("Time is up: {length} timer");
        let t = Telling::new(alert, [title.clone(), String::new()], ["", if repeats { "Stop timer" } else { "Start again" }])
            .with_brief(Brief::new(alert, format!("Time is up: {length}"), ""));
        let again = Rc::new(self.me.link(move |a: &Announcer, again| {
            if again == Some(true) {
                a.stage.timing.act(if repeats { Action::Stop } else { Action::Start });
            }
        }));
        let missed = Some([title, format!("It ended at {}.", clock::text_at(clock::utc()))]);
        // Nobody can see TickLet, so the card says it.
        let way = Cell::new(hidden.then_some(Way::Banner));
        self.post(Message { way, missed, wanted: true, ..Message::new(t, again) }, stay, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_app_has_a_note_of_its_own_in_windows() {
        let t = Telling::new(Alert::Limit, ["T".into(), "D".into()], ["", ""]);
        assert_eq!((t.tag().as_str(), t.asks()), ("limit", false));
        let [a, b] = ["a.exe", "b.exe"].map(|n| t.clone().about(n).tag());
        assert!(a != b && a.starts_with("limit-") && !a.contains(".exe") && a.len() < 64);
        assert!(Telling { main: "OK", ..t }.asks());
    }
}
