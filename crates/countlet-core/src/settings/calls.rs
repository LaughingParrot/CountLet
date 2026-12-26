//! The apps and websites that the user calls with. In one of these, sound alone is a call.

use crate::browser::is_within;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Known from the start. An app can have several files, one for each way to install it.
pub const KNOWN: [(&str, &[&str], &[&str]); 11] = [
    ("Discord", &["discord.exe"], &["discord.com"]),
    ("Google Meet", &[], &["meet.google.com"]),
    ("Jitsi Meet", &[], &["meet.jit.si"]),
    ("Microsoft Teams", &["ms-teams.exe", "teams.exe"], &["teams.microsoft.com", "teams.live.com", "teams.cloud.microsoft"]),
    ("Signal", &["signal.exe"], &[]),
    ("Slack", &["slack.exe"], &["app.slack.com"]),
    ("Telegram", &["telegram.exe"], &["web.telegram.org"]),
    ("Viber", &["viber.exe"], &[]),
    ("Webex", &["ciscocollabhost.exe", "webexhost.exe", "atmgr.exe"], &["webex.com"]),
    ("WhatsApp", &["whatsapp.exe", "whatsapp.root.exe"], &["web.whatsapp.com"]),
    ("Zoom", &["zoom.exe"], &["app.zoom.us"]),
];

/// Names in lower case: the file of an app, or the address of a website.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CallSettings {
    pub apps: BTreeSet<String>,
    pub sites: BTreeSet<String>,
    /// Known ones that the user does not call with.
    pub off: BTreeSet<String>,
}

/// One row of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caller {
    pub title: String,
    pub site: bool,
    pub names: Vec<String>,
    pub known: bool,
    pub on: bool,
}

impl CallSettings {
    fn known(site: bool) -> impl Iterator<Item = &'static str> {
        KNOWN.iter().flat_map(move |(_, apps, sites)| if site { *sites } else { *apps }).copied()
    }

    fn own(&self, site: bool) -> &BTreeSet<String> {
        if site { &self.sites } else { &self.apps }
    }

    /// The names of all that count now.
    pub fn all(&self, site: bool) -> Vec<String> {
        let known = Self::known(site).filter(|n| !self.off.contains(*n)).map(str::to_owned);
        known.chain(self.own(site).iter().cloned()).collect()
    }

    pub fn has(&self, site: bool, name: &str) -> bool {
        let name = name.to_lowercase();
        self.all(site).iter().any(|n| if site { is_within(&name, n) } else { *n == name })
    }

    pub fn set(&mut self, site: bool, name: &str, on: bool) {
        let name = name.trim().to_lowercase();
        if name.is_empty() {
            return;
        }
        let known: Vec<_> = Self::known(site).filter(|n| if site { is_within(&name, n) } else { *n == name }).collect();
        let own = if site { &mut self.sites } else { &mut self.apps };
        match on {
            true if known.is_empty() => {
                own.insert(name);
            }
            true => self.off.retain(|n| !known.contains(&n.as_str())),
            false => {
                own.retain(|n| if site { !is_within(&name, n) } else { *n != name });
                self.off.extend(known.into_iter().map(str::to_owned));
            }
        }
    }

    /// The whole list as the user sees it: their own first, then the known ones.
    pub fn rows(&self) -> Vec<Caller> {
        let own = |site: bool| {
            self.own(site).iter().map(move |n| {
                let title = if site { n.clone() } else { n.strip_suffix(".exe").unwrap_or(n).to_owned() };
                Caller { title, site, names: vec![n.clone()], known: false, on: true }
            })
        };
        let known = KNOWN.iter().flat_map(|(title, apps, sites)| [(false, *apps), (true, *sites)].map(|(site, names)| (*title, site, names)));
        let known = known.filter(|(_, _, names)| !names.is_empty()).map(|(title, site, names)| Caller {
            title: title.into(),
            site,
            names: names.iter().map(|n| n.to_string()).collect(),
            known: true,
            on: names.iter().any(|n| !self.off.contains(*n)),
        });
        own(false).chain(own(true)).chain(known).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_known_ones_are_there_and_can_be_turned_off() {
        let mut c = CallSettings::default();
        assert!(c.has(false, "Zoom.exe") && c.has(true, "meet.google.com") && c.has(true, "company.webex.com"));
        assert!(!c.has(false, "notes.exe") && !c.has(true, "video.example") && !c.has(true, "google.com"));
        c.set(false, "ZOOM.exe", false);
        c.set(true, "company.webex.com", false);
        assert!(!c.has(false, "zoom.exe") && !c.has(true, "webex.com") && c.apps.is_empty());
        c.set(false, "zoom.exe", true);
        assert!(c.has(false, "zoom.exe") && c.apps.is_empty(), "it is the known one again");
    }

    #[test]
    fn own_ones_come_and_go() {
        let mut c = CallSettings::default();
        c.set(false, "Talk.exe", true);
        c.set(true, "talk.example", true);
        assert!(c.has(false, "talk.exe") && c.has(true, "m.talk.example"));
        assert_eq!((c.rows()[0].title.as_str(), c.rows()[1].title.as_str()), ("talk", "talk.example"));
        c.set(false, "talk.exe", false);
        c.set(true, "m.talk.example", false);
        assert_eq!(c, CallSettings::default());
    }

    #[test]
    fn every_known_name_is_in_lower_case_and_there_once() {
        for site in [false, true] {
            let all: Vec<_> = CallSettings::known(site).collect();
            assert!(all.iter().all(|n| **n == n.to_lowercase() && n.ends_with(".exe") != site));
            assert_eq!(all.iter().collect::<BTreeSet<_>>().len(), all.len());
        }
    }
}
