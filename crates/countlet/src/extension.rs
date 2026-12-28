//! What the window of the browser extension shows and changes. It changes the same lists as the settings, and only for
//! what that browser has in front.

use crate::{
    parts::saved::Saved,
    signal::Me,
    tracking::Tracking,
    usage::{Ask, Look, Report},
    win::{call, clock, link::{self, Word}},
};
use countlet_core::{
    around::{limit_for, press, Here as Place},
    browser::{placed, Shown},
    care::Reply as Said,
    extension::{here, Answer, Asked, Here, Reply, Request, Status, Times, What},
    status::pause_text,
};
use slint::{Timer, TimerMode};
use std::{
    cell::RefCell,
    collections::BTreeSet,
    rc::Rc,
    time::Duration,
};

/// How often to look whether the browsers with a call are still there.
const CHECK: Duration = Duration::from_secs(5);
const RULED: &str = "One of your rules covers this. You can change it in the settings of CountLet.";

pub struct ExtensionTalk {
    me: Me<ExtensionTalk>,
    saved: Rc<Saved>,
    tracking: Rc<Tracking>,
    /// What the browsers were told last.
    told: RefCell<Option<Status>>,
    /// The connections in which a website that the user calls with can be heard.
    calling: RefCell<BTreeSet<isize>>,
    check: Timer,
}

impl ExtensionTalk {
    pub fn new(saved: Rc<Saved>, tracking: Rc<Tracking>) -> Rc<Self> {
        Rc::new_cyclic(|me| ExtensionTalk {
            me: Me::new(me),
            saved,
            tracking,
            told: RefCell::default(),
            calling: RefCell::default(),
            check: Timer::default(),
        })
    }

    fn status(&self) -> Status {
        let (now, day) = (clock::utc(), clock::secs_of_day());
        Status::new(env!("CARGO_PKG_VERSION"), &self.saved.settings().borrow(), now, call::is_on(), |p| pause_text(p, now, day))
    }

    /// Tells all browsers how CountLet stands, if that has changed.
    pub fn follow(&self) {
        let status = self.status();
        if self.told.borrow().as_ref() != Some(&status) {
            link::tell_status(&status);
            self.told.replace(Some(status));
        }
    }

    pub fn heard(&self, relay: isize, word: Word) {
        match word {
            Word::Hello => link::give_status(relay, &self.status()),
            Word::Gone => self.calls(relay, false),
            Word::Call(on) => self.calls(relay, on),
            Word::Asked(a) => self.asked(relay, a),
        }
    }

    fn calls(&self, relay: isize, on: bool) {
        let mut calling = self.calling.borrow_mut();
        if on { calling.insert(relay) } else { calling.remove(&relay) };
        call::set_site(!calling.is_empty());
        match calling.is_empty() {
            true => self.check.stop(),
            // One that ends without a word must not keep a call going for ever.
            false => self.check.start(TimerMode::Repeated, CHECK, self.me.call(|e| {
                let gone = e.calling.borrow().iter().copied().find(|r| !link::exists(*r));
                gone.into_iter().for_each(|r| e.calls(r, false));
            })),
        }
    }

    fn asked(&self, relay: isize, a: Asked) {
        let answer = |answer| link::reply(relay, &Reply { id: a.id, answer });
        match a.request {
            Request::Track {} => self.tracking.turn(true),
            Request::Resume {} => self.tracking.freeze(None),
            Request::Websites {} => self.tracking.change(|u| u.sites = true),
            Request::Private { on } => self.tracking.change(|u| u.private = on),
            Request::Pages { on } => self.tracking.change(|u| u.pages.asks = on),
            // The relay does that by itself.
            Request::Open {} => {}
            Request::Day {} if self.tracking.is_running() => return self.tracking.ask(Ask::Day(relay, a.id)),
            Request::Day {} => return answer(Answer::Gone {}),
            request => return self.asked_about(relay, a.id, request),
        }
        answer(Answer::Done {});
    }

    fn asked_about(&self, relay: isize, id: u32, request: Request) {
        let Some(name) = request.name().map(str::to_owned) else { return };
        let knows = self.tracking.is_running() && self.saved.settings().borrow().usage.may_know(&name);
        if knows {
            return self.look(Look { relay, id, name, limit: None, request, note: None });
        }
        // Without tracking no name is told, except with a click on this.
        let answer = match request {
            Request::Press { what: What::Call, .. } => {
                let exe = self.tracking.known.browser_of(relay);
                let note = self.apply(&exe, &name, &request);
                self.view(&exe, &name, &Times::default(), note)
            }
            _ => Answer::Gone {},
        };
        link::reply(relay, &Reply { id, answer });
    }

    /// Asks usage tracking whether this is in front there, and for its time.
    fn look(&self, l: Look) {
        let name = placed(&l.name, &self.tracking.known.browser_of(l.relay));
        let limit = limit_for(&self.saved.settings().borrow(), true, &name).cloned();
        self.tracking.ask(Ask::Shown(Box::new(Look { limit, ..l })));
    }

    fn view(&self, exe: &str, name: &str, t: &Times, note: Option<String>) -> Answer {
        let h = here(&self.saved.settings().borrow(), exe, name, t, clock::utc());
        Answer::Here(Box::new(Here { note, ..h }))
    }

    /// Carries out a wish about what is in front. Gives why it could not be done.
    fn apply(&self, exe: &str, name: &str, r: &Request) -> Option<String> {
        let place = Place { exe: exe.into(), site: Some(name.into()), ..Default::default() };
        let limited = || limit_for(&self.saved.settings().borrow(), true, &placed(name, exe)).map(|l| l.name.clone());
        let done = match r {
            Request::Press { what, .. } => self.tracking.press(|s| press(s, what.deed(), &place, clock::utc())),
            Request::More { .. } => {
                limited().into_iter().for_each(|name| self.tracking.reply(Said::More { site: true, name }));
                true
            }
            Request::Free { .. } => {
                limited().into_iter().for_each(|name| self.tracking.set_free(true, &name, true));
                true
            }
            Request::Counts { category, .. } => {
                if let Some(Shown::Page(word)) = Shown::from_key(name) {
                    self.tracking.change(|u| {
                        u.pages.put(&word, category);
                    });
                }
                true
            }
            _ => true,
        };
        (!done).then(|| RULED.into())
    }

    /// Takes what usage tracking has found out. True if this was for the extension.
    pub fn take(&self, r: &Report) -> bool {
        match r {
            Report::Shown(l, None) => link::reply(l.relay, &Reply { id: l.id, answer: Answer::Gone {} }),
            Report::Shown(l, Some(t)) => match &l.request {
                Request::Here { .. } => {
                    link::reply(l.relay, &Reply { id: l.id, answer: self.view(&self.tracking.known.browser_of(l.relay), &l.name, t, l.note.clone()) });
                }
                wish => {
                    let note = self.apply(&self.tracking.known.browser_of(l.relay), &l.name, wish);
                    self.look(Look { request: Request::Here { name: l.name.clone() }, note, ..(**l).clone() });
                }
            },
            Report::Day(relay, id, day) => link::reply(*relay, &Reply { id: *id, answer: Answer::Day(day.clone()) }),
            _ => return false,
        }
        true
    }
}
