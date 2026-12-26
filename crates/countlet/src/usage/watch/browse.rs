//! The talk with browsers: what they show, what they have to know, and which of their pages nobody has named yet.

use super::{events::now, link, Thread, SETTLE};
use crate::{usage::{browsers::{Now as Showing, SETTLE_MS}, locked, Report}, win::{call, group, program::{behind, Seen}, window}};
use countlet_core::browser::{Message, Page, Shown, Wishes};
use std::collections::BTreeSet;
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

/// More than all pages of one browser that people open.
const MOST_UNNAMED: usize = 50;

impl<T: Fn(Report)> Thread<T> {
    pub(super) fn browser(&mut self, news: link::News) {
        let changed = match news.said {
            None => self.browsers.gone(news.relay),
            Some((_, Message::Ask)) if !self.ready => false,
            Some((exe, Message::Ask)) => self.browsers.heard(news.relay, &exe, None),
            Some((exe, Message::Page(page, number))) => {
                self.note_page(&page);
                self.browsers.heard(news.relay, &exe, Some((page, number)))
            }
            Some((exe, Message::Access(private))) => {
                let new = self.browsers.heard(news.relay, &exe, None);
                self.browsers.allows(news.relay, private) || new
            }
            Some((_, Message::Answer(word, category))) => {
                // Any program could send this, so it changes nothing that was not asked.
                if self.open_pages().contains(&word) {
                    (self.tell)(Report::PageAnswer(word, category));
                }
                false
            }
            Some((exe, Message::Call(on))) => {
                let new = self.browsers.heard(news.relay, &exe, None);
                self.browsers.calls(news.relay, on);
                new
            }
            Some((_, Message::Left(number))) => {
                self.browsers.left(news.relay, number);
                false
            }
        };
        call::set_site(self.browsers.is_calling());
        if changed {
            (self.tell)(Report::Browsers(self.browsers.connected()));
            let there = self.browsers.relays();
            self.wished.retain(|r, _| there.contains(r));
        }
        self.browse(false);
    }

    fn note_page(&mut self, page: &Page) {
        let settings = self.watcher.settings();
        if let Page::Shown(shown @ Shown::Page(word)) = page {
            if settings.records(shown) && settings.pages.category(word).is_none() && self.unnamed.len() < MOST_UNNAMED {
                self.unnamed.insert(word.clone());
            }
        }
    }

    /// The pages of browsers about which only the user can say where their time counts.
    fn open_pages(&self) -> BTreeSet<String> {
        let names = &self.watcher.settings().pages;
        let all = self.unnamed.iter().chain(names.later());
        all.filter(|w| names.category(w).is_none()).cloned().collect()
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
            self.browsers.is_shown_in(front.0 as isize, exe);
        }
        match self.browsers.now(exe.as_deref(), marked, settled, now().at) {
            Showing::Known(shown, since) => self.watcher.shows(shown, since),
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
        let names = &self.watcher.settings().pages;
        let wishes = Wishes {
            parts: self.parts(),
            quiet: self.quiet.clone(),
            asks: self.open_pages().into_iter().collect(),
            later: names.later().cloned().collect(),
            pages: names.categories(),
            calls: self.health.calls.all(true),
        };
        for relay in relays {
            let old = self.wished.get(&relay);
            // It may have muted tabs for an earlier CountLet, so it hears even that there is nothing.
            if old != Some(&wishes) && link::wish(relay, &wishes) {
                self.wished.insert(relay, wishes.clone());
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
