//! The pages of a browser itself, such as its settings and downloads. The extension says only the first word of their
//! address, and here is where the time of each word counts.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const MISCELLANEOUS: &str = "Miscellaneous";
const NEW_TAB: &str = "New tab";
const SETTINGS: &str = "Settings";
const HISTORY: &str = "History";
const DOWNLOADS: &str = "Downloads";
const BOOKMARKS: &str = "Bookmarks";
const EXTENSIONS: &str = "Extensions";
const BUILT_IN: [&str; 6] = [NEW_TAB, SETTINGS, HISTORY, DOWNLOADS, BOOKMARKS, EXTENSIONS];

const LONGEST_WORD: usize = 40;
/// In characters.
pub const LONGEST_NAME: usize = 30;
const MOST_WORDS: usize = 200;
/// A shorter word can stand in another one by chance.
const TELLING: usize = 6;

/// What browsers call these pages. The last ones are for technical matters, about which nobody needs to be asked.
const WORDS: [(&str, &[&str]); 7] = [
    (NEW_TAB, &["newtab", "new-tab", "new-tab-page", "ntp", "home", "start", "startpage", "start-page", "speeddial", "welcome"]),
    (SETTINGS, &["settings", "setting", "preferences", "prefs", "options", "passwords", "password-manager", "logins", "autofill"]),
    (HISTORY, &["history", "journeys", "firefoxview"]),
    (DOWNLOADS, &["downloads", "download"]),
    (BOOKMARKS, &["bookmarks", "bookmark", "favorites", "favourites", "favorite", "favourite", "readinglist", "reading-list"]),
    (EXTENSIONS, &["extensions", "extension", "addons", "add-ons", "plugins", "themes", "apps"]),
    ("", &[
        "flags", "version", "about", "config", "gpu", "blank", "srcdoc", "credits", "license", "terms", "rights", "support",
        "memory", "processes", "performance", "components", "crashes", "crash", "policy", "system", "inspect", "devtools",
        "debugging", "tracing", "internals", "net-export", "networking", "dino", "error", "neterror", "certificate",
    ]),
];

/// Whether the extension may send this as the word of a page.
pub fn is_word(text: &str) -> bool {
    let fine = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    (1..=LONGEST_WORD).contains(&text.len()) && text.chars().all(fine)
}

/// Where a word belongs that the user has not been asked about. Empty means Miscellaneous.
fn usual(word: &str) -> Option<&'static str> {
    let of = |w: &str| WORDS.iter().find(|(_, all)| all.contains(&w)).map(|(name, _)| *name);
    let parts = || word.split('-').filter_map(of);
    let inside = || WORDS.iter().find(|(name, all)| !name.is_empty() && all.iter().any(|w| w.len() >= TELLING && word.contains(w)));
    // A part that names a page says more than one such as "internals".
    of(word)
        .or_else(|| parts().find(|name| !name.is_empty()))
        .or_else(|| inside().map(|(name, _)| *name))
        .or_else(|| parts().next())
}

/// What the user has said about words that are not in the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PageNames {
    /// Whether to ask about a page that is not known yet. Otherwise it counts as Miscellaneous.
    pub asks: bool,
    /// The category of each word. Empty means Miscellaneous.
    places: BTreeMap<String, String>,
    /// The user was asked and has not decided. They count as Miscellaneous, and nobody asks again.
    later: BTreeSet<String>,
}

impl Default for PageNames {
    fn default() -> Self {
        PageNames { asks: true, places: BTreeMap::new(), later: BTreeSet::new() }
    }
}

impl PageNames {
    /// Empty for Miscellaneous, and nothing if only the user can say it.
    pub fn category(&self, word: &str) -> Option<&str> {
        self.known(word).or_else(|| (!self.asks || self.later.contains(word)).then_some(""))
    }

    fn known(&self, word: &str) -> Option<&str> {
        self.places.get(word).map(String::as_str).or_else(|| usual(word))
    }

    pub fn later(&self) -> impl Iterator<Item = &String> {
        self.later.iter()
    }

    pub fn words(&self) -> impl Iterator<Item = &String> {
        self.places.keys().chain(&self.later)
    }

    /// All categories but Miscellaneous, those of the user last.
    pub fn categories(&self) -> Vec<String> {
        let own: BTreeSet<_> = self.places.values().filter(|n| !n.is_empty() && !BUILT_IN.contains(&n.as_str())).collect();
        BUILT_IN.into_iter().map(str::to_owned).chain(own.into_iter().cloned()).collect()
    }

    /// A category as the user types it, in the spelling that is there already. Empty for Miscellaneous.
    fn named(&self, text: &str) -> Option<String> {
        let name = category_name(text)?;
        if name.eq_ignore_ascii_case(MISCELLANEOUS) {
            return Some(String::new());
        }
        let known = self.categories().into_iter().find(|c| c.to_lowercase() == name.to_lowercase());
        Some(known.unwrap_or(name))
    }

    /// Puts a word into a category, new or not. False if the name cannot be used, or if there are too many words.
    pub fn put(&mut self, word: &str, category: &str) -> bool {
        let fits = self.places.len() < MOST_WORDS || self.places.contains_key(word);
        let Some(name) = self.named(category).filter(|_| is_word(word) && fits) else { return false };
        self.later.remove(word);
        self.places.insert(word.into(), name);
        true
    }

    pub fn put_off(&mut self, word: &str) {
        if is_word(word) && self.known(word).is_none() && self.later.len() < MOST_WORDS {
            self.later.insert(word.into());
        }
    }

    pub fn repair(&mut self) {
        let typed = std::mem::take(self);
        self.asks = typed.asks;
        for (word, name) in typed.places {
            self.put(&word, if name.is_empty() { MISCELLANEOUS } else { &name });
        }
        typed.later.iter().for_each(|w| self.put_off(w));
    }
}

/// The name of a category, or nothing if the text cannot be one.
pub fn category_name(text: &str) -> Option<String> {
    let name = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let fine = (1..=LONGEST_NAME).contains(&name.chars().count()) && !name.chars().any(char::is_control);
    fine.then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_page_has_one_name_in_all_browsers() {
        let none = PageNames::default();
        for (word, want) in [
            ("newtab", Some(NEW_TAB)),
            ("new-tab-page", Some(NEW_TAB)),
            ("preferences", Some(SETTINGS)),
            ("favorites", Some(BOOKMARKS)),
            ("addons", Some(EXTENSIONS)),
            ("bookmarks-side-panel", Some(BOOKMARKS)),
            ("extensions-internals", Some(EXTENSIONS)),
            ("downloadmanager", Some(DOWNLOADS)),
            ("flags", Some("")),
            ("sync-internals", Some("")),
            ("wallet", None),
            ("upstart", None),
        ] {
            assert_eq!(none.category(word), want, "{word}");
        }
    }

    #[test]
    fn no_word_stands_in_two_places() {
        let mut all: Vec<_> = WORDS.iter().flat_map(|(_, w)| *w).collect();
        assert!(all.iter().all(|w| is_word(w)));
        let count = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), count);
    }

    #[test]
    fn the_user_decides_about_the_others() {
        let mut p = PageNames::default();
        p.put_off("wallet");
        p.put_off("settings");
        assert_eq!(p.later().collect::<Vec<_>>(), ["wallet"], "nothing to ask about the other one");
        assert_eq!((p.category("wallet"), p.category("upstart")), (Some(""), None), "asked once is enough");
        p.asks = false;
        assert_eq!(p.category("upstart"), Some(""));
        p.repair();
        p.asks = true;
        assert_eq!((p.category("wallet"), p.category("upstart")), (Some(""), None), "nothing is forgotten");
        assert!(p.put("wallet", "  My   money ") && p.later().next().is_none());
        assert_eq!(p.category("wallet"), Some("My money"));
        assert!(p.put("rewards", "MY MONEY") && p.put("games", "miscellaneous") && p.put("history", "new TAB"));
        assert_eq!((p.category("rewards"), p.category("games"), p.category("history")), (Some("My money"), Some(""), Some(NEW_TAB)));
        assert_eq!(p.categories()[5..], [EXTENSIONS, "My money"]);
        let long = "x".repeat(LONGEST_NAME + 1);
        for (word, name) in [("wallet", ""), ("wallet", " \n"), ("wallet", long.as_str()), ("a/b", "A"), ("", "A")] {
            assert!(!p.put(word, name), "{word} {name}");
        }
        assert_eq!(p.category("wallet"), Some("My money"));
    }

    #[test]
    fn odd_settings_are_put_right() {
        let long = "y".repeat(99);
        let text = format!(
            r#"{{"places":{{"wallet":" a  b ","https://x.org":"C","games":"","{long}":"D","x":"{long}"}},"later":["wallet","News","rewards"]}}"#
        );
        let mut p: PageNames = serde_json::from_str(&text).unwrap();
        p.repair();
        assert_eq!((p.category("wallet"), p.category("games")), (Some("a b"), Some("")));
        assert_eq!(p.words().collect::<Vec<_>>(), ["games", "wallet", "rewards"]);
        for i in 0..MOST_WORDS + 9 {
            p.put(&format!("w{i}"), "A");
        }
        assert_eq!(p.places.len(), MOST_WORDS);
        assert!(p.put("wallet", "B"), "a word that is there can still change");
    }
}
