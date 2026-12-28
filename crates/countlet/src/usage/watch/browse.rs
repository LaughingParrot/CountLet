//! The talk with browsers: what they show, what they have to know, and which of their pages nobody has named yet.

use super::{events::{now, NEWS}, link, Thread, SETTLE};
use crate::{usage::{browsers::{Now as Showing, SETTLE_MS}, locked, Report}, win::{group, program::{behind, Seen}, window}};
use countlet_core::browser::{told_to, Message, Shown, Wishes};
use std::collections::{BTreeSet, VecDeque};
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

impl<T: Fn(Report)> Thread<T> {
    /// Takes in everything that browsers have said until now.
    pub(super) fn hear_browsers(&mut self) {
        while let Some(news) = NEWS.with_borrow_mut(VecDeque::pop_front) {
            self.browser(news);
        }
    }

    fn browser(&mut self, news: link::News) {
        let changed = match news.said {
            None => self.browsers.gone(news.relay),
            Some((_, Message::Ask)) if !self.ready => false,
            Some((exe, Message::Ask)) => self.browsers.heard(news.relay, &exe, None),
            Some((exe, Message::Page(page, number))) => {
                self.browsers.heard(news.relay, &exe, Some((page, number)))
            }
            Some((exe, Message::Access(private))) => {
                let new = self.browsers.heard(news.relay, &exe, None);
                self.browsers.allows(news.relay, private) || new
            }
            // The main thread hears of calls, because they count also without tracking.
            Some((_, Message::Call(_))) => false,
            Some((_, Message::Left(number))) => {
                self.browsers.left(news.relay, number);
                false
            }
        };
        if changed {
            (self.tell)(Report::Browsers(self.browsers.connected()));
            let there = self.browsers.relays();
            self.wished.retain(|r, _| there.contains(r));
        }
        self.browse(false);
    }

    /// Tells when a page of the browser is in front about which only the user can say where its time counts.
    fn note_page(&mut self, shown: Option<&Shown>, window: isize) {
        let settings = self.watcher.settings();
        let word = shown.filter(|s| settings.records(s)).and_then(|s| if let Shown::Page(word) = s { Some(word) } else { None });
        let new = word.filter(|w| settings.pages.category(w).is_none()).map(|w| (w.clone(), window));
        if self.unnamed != new {
            self.unnamed = new.clone();
            (self.tell)(Report::Unnamed(new));
        }
    }

    /// Notes what the browser in front shows.
    pub(super) fn browse(&mut self, asked: bool) {
        let exe = self.watcher.exe().map(str::to_owned);
        // The taskbar or a menu of Windows may cover the browser for a moment.
        let settled = asked && matches!(behind(unsafe { GetForegroundWindow() }), Seen::App(p) if Some(&p.exe) == exe.as_ref());
        let front = window::whole_app(self.front);
        // Looked at only with the user's consent.
        let marked = self.watcher.settings().private && exe.as_deref().is_some_and(|exe| group::is_private(front, exe));
        if let Some(exe) = exe.as_deref().filter(|_| window::whole_app(unsafe { GetForegroundWindow() }) == front) {
            match marked {
                true => self.browsers.is_private(front.0 as isize),
                false => self.browsers.is_shown_in(front.0 as isize, exe),
            }
        }
        match self.browsers.now(exe.as_deref(), marked, settled, now().at) {
            Showing::Known(shown, since) => {
                self.note_page(shown.as_ref(), front.0 as isize);
                self.watcher.shows(shown, since);
            }
            // Once is enough: a change of window starts it again.
            Showing::Unsure if asked => {}
            Showing::Unsure => self.set_timer(SETTLE, Some(SETTLE_MS)),
        }
        *locked(&self.shown) = self.browsers.shown();
    }

    /// Tells every browser what it has to know, when that has changed. One that did not hear it is told again.
    pub(super) fn wish(&mut self) {
        let relays = self.browsers.relays();
        if relays.is_empty() {
            return;
        }
        let parts = self.parts();
        for relay in relays {
            let exe = self.browsers.exe_of(relay);
            let quiet: BTreeSet<_> = self.quiet.iter().filter_map(|name| told_to(name, exe)).collect();
            let wishes = Wishes { parts: parts.clone(), quiet: quiet.into_iter().collect() };
            let old = self.wished.get(&relay);
            // It may have muted tabs for an earlier CountLet, so it hears even that there is nothing.
            if old != Some(&wishes) && link::wish(relay, &wishes) {
                self.wished.insert(relay, wishes);
            }
        }
    }

    /// The parts of websites that the user has named.
    fn parts(&self) -> Vec<String> {
        let limits = self.health.limits.iter().filter(|l| self.health.on && l.site && l.name.contains('/'));
        let tracked = self.watcher.settings().addresses.iter();
        let focus = self.focus.iter().flat_map(|(_, l)| &l.targets).filter(|t| t.site && t.name.contains('/'));
        let all: BTreeSet<_> =
            limits.map(|l| l.name.clone()).chain(tracked.cloned()).chain(focus.map(|t| t.name.clone())).collect();
        all.into_iter().collect()
    }
}
