//! The websites of AI chats on which the browser extension offers to add usage.

use crate::{browser::typed_site, extension::Chat};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// What the user reads, the website, and whether it counts from the beginning.
const KNOWN: [(&str, &str, bool); 5] = [
    ("Claude", "claude.ai", true),
    ("ChatGPT", "chatgpt.com", true),
    ("Gemini", "gemini.google.com", true),
    ("Copilot", "copilot.microsoft.com", false),
    ("Perplexity", "www.perplexity.ai", false),
];
const MOST: usize = 50;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChatSettings {
    /// The known ones that the user has switched to the other state than at the beginning.
    pub switched: BTreeSet<String>,
    /// Those that the user has added.
    pub own: BTreeSet<String>,
}

/// One row of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatRow {
    pub chat: Chat,
    pub known: bool,
    pub on: bool,
}

/// Websites go without their www.
fn site_of(known: &str) -> &str {
    known.strip_prefix("www.").unwrap_or(known)
}

impl ChatSettings {
    pub fn rows(&self) -> Vec<ChatRow> {
        let known = KNOWN.iter().map(|(name, site, on)| {
            let site = site_of(site);
            ChatRow { chat: Chat { name: (*name).into(), site: site.into() }, known: true, on: *on != self.switched.contains(site) }
        });
        let own = self.own.iter().map(|s| ChatRow { chat: Chat { name: s.clone(), site: s.clone() }, known: false, on: true });
        known.chain(own).collect()
    }

    /// Those that count now.
    pub fn open(&self) -> Vec<Chat> {
        self.rows().into_iter().filter(|r| r.on).map(|r| r.chat).collect()
    }

    /// A known one can be off, but stays in the list. One of the user leaves it.
    pub fn set(&mut self, site: &str, on: bool) {
        if let Some((_, _, first)) = KNOWN.iter().find(|(_, s, _)| site_of(s) == site) {
            match on == *first {
                true => self.switched.remove(site),
                false => self.switched.insert(site.into()),
            };
        } else if !on {
            self.own.remove(site);
        } else if self.own.len() < MOST {
            self.own.insert(site.into());
        }
    }

    /// Adds a website as the user types it. False if it is none.
    pub fn add(&mut self, text: &str) -> bool {
        let site = typed_site(text);
        site.iter().for_each(|s| self.set(s, true));
        site.is_some()
    }

    pub(super) fn repair(&mut self) {
        let typed = std::mem::take(self);
        self.switched = typed.switched.into_iter().filter(|s| KNOWN.iter().any(|(_, k, _)| site_of(k) == s)).collect();
        typed.own.iter().for_each(|s| {
            self.add(s);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(c: &ChatSettings) -> Vec<String> {
        c.open().into_iter().map(|c| c.site).collect()
    }

    #[test]
    fn built_in_ones_can_be_off_but_not_deleted() {
        let mut c = ChatSettings::default();
        assert_eq!(open(&c), ["claude.ai", "chatgpt.com", "gemini.google.com"]);
        c.set("claude.ai", false);
        c.set("perplexity.ai", true);
        assert_eq!(open(&c), ["chatgpt.com", "gemini.google.com", "perplexity.ai"]);
        assert_eq!(c.rows().len(), KNOWN.len());
        c.set("claude.ai", true);
        c.set("perplexity.ai", false);
        assert_eq!(c, ChatSettings::default());
    }

    #[test]
    fn an_own_one_is_a_website_name() {
        let mut c = ChatSettings::default();
        assert!(c.add("https://www.Chat.example/new?q=1") && !c.add("chat") && !c.add(""));
        assert!(c.add("claude.ai") && c.own.len() == 1, "no second one of a known one");
        assert_eq!(c.rows().last().map(|r| (r.chat.site.as_str(), r.known)), Some(("chat.example", false)));
        c.set("chat.example", false);
        assert_eq!(c, ChatSettings::default());
    }

    #[test]
    fn a_damaged_list_is_repaired() {
        let mut c = ChatSettings { switched: ["x.org".into(), "claude.ai".into()].into(), own: ["not a site".into(), "chatgpt.com".into()].into() };
        c.repair();
        assert_eq!(c, ChatSettings { switched: ["claude.ai".into()].into(), own: BTreeSet::new() });
    }
}
