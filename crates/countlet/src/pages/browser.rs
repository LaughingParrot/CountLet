//! What the user can say about browsers: where the time on their own pages counts, and whether each lets the extension
//! see that a private window is in use.

use super::{strings, Page};
use crate::{
    parts::{saved::Saved, views::Views},
    signal::Me,
    tracking::Tracking,
    usage::{browsers::Connected, Ask, Report},
    Live, PageWord, PrivateRow,
};
use countlet_core::{
    browser::{can_mark_private, private_steps, title},
    pages::{PageNames, LONGEST_NAME, MISCELLANEOUS},
};
use slint::{ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    rc::Rc,
    time::Duration,
};

/// So long the button says that it checks. A browser answers sooner.
const CHECKING: Duration = Duration::from_millis(700);
const NEW_CATEGORY: &str = "New category…";

pub struct BrowserPage {
    me: Me<BrowserPage>,
    saved: Rc<Saved>,
    tracking: Rc<Tracking>,
    views: Rc<Views>,
    /// The pages for which time was saved.
    recorded: RefCell<Vec<String>>,
    checking: Cell<bool>,
    checked: Timer,
}

/// All pages that the user can place, in the order of the list.
fn words(names: &PageNames, recorded: &[String]) -> Vec<String> {
    recorded.iter().chain(names.words()).collect::<BTreeSet<_>>().into_iter().cloned().collect()
}

fn places(names: &PageNames) -> Vec<String> {
    let new = NEW_CATEGORY.to_owned();
    [MISCELLANEOUS.to_owned()].into_iter().chain(names.categories()).chain([new]).collect()
}

fn page_rows(names: &PageNames, words: &[String], places: &[String]) -> Vec<PageWord> {
    let row = |word: &String| {
        let category = names.category(word);
        let place = places.iter().position(|p| Some(p.as_str()) == category).unwrap_or(0);
        PageWord { word: word.as_str().into(), place: place as i32, asks: category.is_none() }
    };
    words.iter().map(row).collect()
}

fn pages_text(asks: usize) -> String {
    match asks {
        0 => "New tab, Settings, Downloads and others. Only the first word of an address".into(),
        1 => "1 page waits for you to choose where it counts".into(),
        n => format!("{n} pages wait for you to choose where they count"),
    }
}

/// Whether the time in private windows of this browser is known, as far as CountLet can tell.
fn is_allowed(c: &Connected) -> Option<bool> {
    if can_mark_private(&c.exe) { Some(true) } else { c.private }
}

fn private_row(c: &Connected) -> PrivateRow {
    let (state, steps) = match is_allowed(c) {
        Some(true) => ("Private window tracking is on", "Nothing more to do".to_owned()),
        Some(false) => ("Not allowed yet", format!("{}.", private_steps(&c.exe))),
        None => ("Not known yet", "Restart this browser, so that it loads the new version of the extension.".to_owned()),
    };
    PrivateRow { name: title(&c.exe).into(), state: state.into(), steps: steps.into(), on: is_allowed(c) == Some(true) }
}

fn private_text(all: &[Connected]) -> String {
    let named = |allowed: bool| {
        let names = all.iter().filter(|c| (is_allowed(c) == Some(true)) == allowed).map(|c| title(&c.exe));
        names.collect::<Vec<_>>().join(", ")
    };
    match (named(true), named(false)) {
        (on, off) if on.is_empty() && off.is_empty() => "No browser is connected yet".into(),
        (on, off) if off.is_empty() => format!("Tracked in {on}"),
        (_, off) => format!("Not allowed yet in {off}"),
    }
}

impl BrowserPage {
    pub fn new(saved: Rc<Saved>, tracking: Rc<Tracking>, views: Rc<Views>) -> Rc<Self> {
        Rc::new_cyclic(|me| BrowserPage {
            me: Me::new(me),
            saved,
            tracking,
            views,
            recorded: RefCell::default(),
            checking: Cell::new(false),
            checked: Timer::default(),
        })
    }

    fn check(&self) {
        self.checking.set(true);
        self.tracking.ask(Ask::Access);
        self.checked.start(TimerMode::SingleShot, CHECKING, self.me.call(|p| {
            p.checking.set(false);
            p.views.fill();
        }));
        self.views.fill();
    }

    fn word(&self, i: i32) -> Option<String> {
        let all = words(&self.saved.settings().borrow().usage.pages, &self.recorded.borrow());
        usize::try_from(i).ok().and_then(|i| all.into_iter().nth(i))
    }

    /// False if the category cannot be used.
    fn put(&self, word: &str, category: &str) -> bool {
        let mut done = false;
        self.tracking.change(|u| done = u.pages.put(word, category));
        done
    }

    fn place(&self, (i, place): (i32, i32)) {
        let place = usize::try_from(place).ok().and_then(|n| {
            let all = places(&self.saved.settings().borrow().usage.pages);
            all.into_iter().nth(n).filter(|p| p != NEW_CATEGORY)
        });
        if let Some((word, place)) = self.word(i).zip(place) {
            self.put(&word, &place);
        }
    }

    fn name(&self, i: i32, text: &str) -> SharedString {
        match self.word(i) {
            Some(word) if !self.put(&word, text) => format!("Enter a name of at most {LONGEST_NAME} characters").into(),
            _ => SharedString::new(),
        }
    }
}

impl Page for BrowserPage {
    fn connect(&self, l: &Live<'_>) {
        l.on_check_browsers(self.me.call(BrowserPage::check));
        l.on_look_at_pages(self.me.call(|p| p.tracking.ask(Ask::Pages)));
        let place = self.me.link(BrowserPage::place);
        l.on_place_page(move |i, n| place((i, n)));
        let me = self.me.weak();
        l.on_name_page(move |i, text| me.upgrade().map_or(SharedString::new(), |p| p.name(i, &text)));
    }

    fn fill(&self, views: &Views) {
        let s = self.saved.settings().borrow();
        let names = &s.usage.pages;
        let connected = self.tracking.known.browsers.borrow();
        let places = places(names);
        let rows = page_rows(names, &words(names, &self.recorded.borrow()), &places);
        let text = pages_text(rows.iter().filter(|r| r.asks).count());
        let private = private_text(&connected);
        views.each(|l| {
            l.set_page_places(strings(places.iter().cloned()));
            l.set_page_words(ModelRc::new(VecModel::from(rows.clone())));
            l.set_page_names_text(text.as_str().into());
            l.set_private_rows(ModelRc::new(VecModel::from(connected.iter().map(private_row).collect::<Vec<_>>())));
            l.set_private_text(private.as_str().into());
            l.set_private_checking(self.checking.get());
        });
    }

    fn news(&self, r: &Report) {
        match r {
            Report::Pages(words) => drop(self.recorded.replace(words.clone())),
            Report::PageAnswer(word, Some(category)) => drop(self.put(word, category)),
            Report::PageAnswer(word, None) => self.tracking.change(|u| u.pages.put_off(word)),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn browser(exe: &str, private: Option<bool>) -> Connected {
        Connected { exe: exe.into(), private }
    }

    #[test]
    fn what_is_said_about_private_windows() {
        let (chrome, edge) = (browser("chrome.exe", Some(true)), browser("msedge.exe", Some(false)));
        assert_eq!(private_text(&[]), "No browser is connected yet");
        assert_eq!(private_text(std::slice::from_ref(&chrome)), "Tracked in Google Chrome");
        assert_eq!(private_text(&[chrome.clone(), edge.clone()]), "Not allowed yet in Microsoft Edge");
        assert!(private_row(&chrome).on && !private_row(&edge).on);
        assert!(private_row(&edge).steps.contains("edge://extensions"));
        assert!(private_row(&browser("firefox.exe", Some(false))).on, "Windows shows them");
        assert_eq!(private_row(&browser("chrome.exe", None)).state, "Not known yet");
    }

    #[test]
    fn the_list_of_pages() {
        let mut names = PageNames::default();
        names.put("rewards", "Shopping");
        names.put_off("wallet");
        let words = words(&names, &["newtab".into(), "rewards".into(), "flags".into()]);
        assert_eq!(words, ["flags", "newtab", "rewards", "wallet"]);
        let places = places(&names);
        let rows = page_rows(&names, &words, &places);
        let told: Vec<_> = rows.iter().map(|r| (places[r.place as usize].as_str(), r.asks)).collect();
        assert_eq!(told, [("Miscellaneous", false), ("New tab", false), ("Shopping", false), ("Miscellaneous", true)]);
        assert_eq!(places.last().map(String::as_str), Some(NEW_CATEGORY));
    }
}
