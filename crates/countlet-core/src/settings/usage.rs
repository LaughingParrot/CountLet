//! What usage tracking may save, for how long, and who may read it.

use super::ChatSettings;
use crate::{browser::{self, Shown}, pages::PageNames, rules::{self, Kind, Rules}};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const MAX_AWAY_MINS: u8 = 60;
/// The most that fits in a box, of years, months or days.
pub const MAX_KEEP: u8 = 99;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unit {
    Days,
    Months,
    Years,
}

/// How long usage data is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Keep {
    Forever,
    /// Up to 1.3.0 it was a number of one unit.
    For(u16, Unit),
    Age { years: u8, months: u8, days: u8 },
}

impl Keep {
    const YEAR: u32 = 365;
    const MONTH: u32 = 30;

    /// `None` is forever.
    pub fn days(self) -> Option<u32> {
        match self {
            Keep::Forever => None,
            Keep::For(n, Unit::Days) => Some(n.into()),
            Keep::For(n, Unit::Months) => Some(u32::from(n) * Self::MONTH),
            Keep::For(n, Unit::Years) => Some(u32::from(n) * Self::YEAR),
            Keep::Age { years, months, days } => {
                Some(u32::from(years) * Self::YEAR + u32::from(months) * Self::MONTH + u32::from(days))
            }
        }
    }

    /// Some data would be deleted at once.
    pub fn is_shorter_than(self, old: Keep) -> bool {
        self.days().unwrap_or(u32::MAX) < old.days().unwrap_or(u32::MAX)
    }

    /// Such as "1 year, 2 months".
    pub fn text(self) -> String {
        let Keep::Age { years, months, days } = self.repaired() else { return "forever".into() };
        let parts = [(years, "year"), (months, "month"), (days, "day")].into_iter().filter(|(n, _)| *n > 0);
        parts.map(|(n, unit)| format!("{n} {unit}{}", if n == 1 { "" } else { "s" })).collect::<Vec<_>>().join(", ")
    }

    /// Never shorter than before, except that nobody has data from more than a hundred years.
    pub fn repaired(self) -> Keep {
        let most = MAX_KEEP;
        let small = |n: u16| u8::try_from(n).ok().filter(|n| *n <= most);
        let (years, months, days) = match (self, self.days()) {
            (_, None) => return Keep::Forever,
            (_, Some(0)) => (0, 0, 1),
            (Keep::Age { years, months, days }, _) => (years, months, days),
            (Keep::For(n, Unit::Days), _) if small(n).is_some() => (0, 0, n as u8),
            (Keep::For(n, Unit::Months), _) if small(n).is_some() => (0, n as u8, 0),
            (_, Some(all)) => {
                let (years, rest) = (all / Self::YEAR, all % Self::YEAR);
                (years.min(most.into()) as u8, (rest / Self::MONTH) as u8, (rest % Self::MONTH) as u8)
            }
        };
        Keep::Age { years: years.min(most), months: months.min(most), days: days.min(most) }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UsageSettings {
    pub on: bool,
    /// UTC in milliseconds.
    pub paused_until: Option<i64>,
    pub away_mins: u8,
    pub keep: Keep,
    /// Apps that are never recorded.
    #[serde(deserialize_with = "rules::read_apps", serialize_with = "rules::write")]
    pub hidden_apps: Rules,
    #[serde(deserialize_with = "rules::read_sites", serialize_with = "rules::write")]
    pub hidden_sites: Rules,
    /// Save the sites that a browser with the extension shows.
    pub sites: bool,
    /// Parts of sites whose time is counted by itself, such as `video.example/shorts`.
    pub addresses: BTreeSet<String>,
    /// Where the time on pages of the browser itself counts.
    pub pages: PageNames,
    /// The report shows the icons of apps.
    pub icons: bool,
    /// Save that a private browser window was in front.
    pub private: bool,
    pub ai: AiSettings,
    pub chats: ChatSettings,
    /// How earlier versions kept what is never recorded.
    #[serde(skip_serializing)]
    pub excepted: BTreeSet<String>,
    #[serde(skip_serializing)]
    pub excepted_sites: BTreeSet<String>,
}

/// What an AI app on this computer may read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AiSettings {
    pub on: bool,
    pub sites: bool,
    pub private: bool,
    /// Sleep, breaks and limits.
    pub health: bool,
}

impl Default for UsageSettings {
    fn default() -> Self {
        UsageSettings {
            on: false,
            paused_until: None,
            away_mins: 5,
            keep: Keep::Age { years: 1, months: 0, days: 0 },
            hidden_apps: Rules::new(Kind::Apps, ""),
            hidden_sites: Rules::new(Kind::Sites, ""),
            sites: false,
            addresses: BTreeSet::new(),
            pages: PageNames::default(),
            icons: true,
            private: false,
            ai: AiSettings::default(),
            chats: ChatSettings::default(),
            excepted: BTreeSet::new(),
            excepted_sites: BTreeSet::new(),
        }
    }
}

impl UsageSettings {
    /// The browser extension looks through them at each page.
    pub const MOST_ADDRESSES: usize = 50;

    pub fn is_excepted(&self, exe: &str) -> bool {
        self.hidden_apps.matches(exe)
    }

    pub fn is_excepted_site(&self, name: &str) -> bool {
        self.hidden_sites.matches(name)
    }

    /// Whether this may be written down now.
    pub fn records(&self, shown: &Shown) -> bool {
        match shown {
            Shown::Private => self.private,
            Shown::Page(_) | Shown::Site(_) => self.sites && !self.is_excepted_site(&shown.key()),
        }
    }

    /// Whether a browser may name this at all, see `Shown::key`. Something that is not recorded can still be shown
    /// with its switch.
    pub fn may_know(&self, key: &str) -> bool {
        if key == browser::PRIVATE_KEY { self.private } else { self.sites }
    }

    /// Whether an AI app may read this. Sharing always needs its own consent, on top of the one for saving.
    pub fn shares(&self, shown: &Shown) -> bool {
        let agreed = match shown {
            Shown::Private => self.ai.private,
            Shown::Site(_) | Shown::Page(_) => self.ai.sites,
        };
        self.ai.on && agreed && self.records(shown)
    }

    /// Whether browsers have anything to tell.
    pub fn needs_browsers(&self) -> bool {
        self.on && (self.sites || self.private)
    }

    pub fn is_paused(&self, wall: i64) -> bool {
        self.paused_until.is_some_and(|until| wall < until)
    }

    pub fn runs_at(&self, wall: i64) -> bool {
        self.on && !self.is_paused(wall)
    }

    pub(super) fn repair(&mut self) {
        self.away_mins = self.away_mins.clamp(1, MAX_AWAY_MINS);
        self.keep = self.keep.repaired();
        self.addresses.retain(|a| a.contains('/') && browser::typed_address(a).as_ref() == Some(a));
        while self.addresses.len() > Self::MOST_ADDRESSES {
            self.addresses.pop_last();
        }
        self.pages.repair();
        self.chats.repair();
        // What is not saved cannot be shared, and saving it again must not share it silently.
        self.ai.sites &= self.sites;
        self.ai.private &= self.private;
        for exe in std::mem::take(&mut self.excepted) {
            self.hidden_apps.add(exe.trim());
        }
        for name in std::mem::take(&mut self.excepted_sites).iter().filter_map(|s| browser::site(s)) {
            self.hidden_sites.add(&name);
        }
    }
}
