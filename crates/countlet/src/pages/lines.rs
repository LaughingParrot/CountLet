//! The list of the usage report: apps with their websites, websites with their parts, and which of them are open.

use crate::usage::figures::{AppTime, Figures, SiteTime};
use countlet_core::report::TOP;
use std::collections::BTreeSet;

/// The colour after those of the apps.
pub const OTHER: i32 = TOP as i32;
const MOST_APPS: usize = 30;
const MOST_SITES: usize = 10;
/// Less than this is left out where a rest is only a matter of rounding.
const LEAST_REST: i64 = 1000;

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// Stays the same while the report changes.
    pub key: String,
    pub name: String,
    pub ms: i64,
    /// Nothing where a number would mean little.
    pub visits: Option<u32>,
    pub colour: i32,
    /// How far it is moved in, as a part of the lines above it.
    pub level: i32,
    /// Whether there is more to see in it.
    pub opens: bool,
    pub open: bool,
}

/// What the user has opened.
#[derive(Debug, Default)]
pub struct Opened(BTreeSet<String>);

impl Opened {
    pub fn turn(&mut self, key: &str) {
        if !self.0.remove(key) {
            self.0.insert(key.into());
        }
    }

    pub fn open(&mut self, key: &str) {
        self.0.insert(key.into());
    }

    fn has(&self, key: &str) -> bool {
        self.0.contains(key)
    }
}

/// The key of an app in the list.
pub fn app_key(a: &AppTime) -> String {
    format!("app {}", a.key())
}

/// The list of apps. `inks` are the colours of the first ones.
pub fn apps(f: &Figures, inks: &[i32], opened: &Opened) -> Vec<Line> {
    let mut lines = Vec::new();
    let one = |lines: &mut Vec<Line>, i: usize| {
        let a = &f.apps[i];
        let key = app_key(a);
        let ink = inks.get(i).copied().unwrap_or(OTHER);
        let (opens, open) = (!a.sites.is_empty(), opened.has(&key));
        let (name, visits) = (a.app.name.clone(), Some(a.visits));
        lines.push(Line { key: key.clone(), name, ms: a.ms, visits, colour: ink, level: 0, opens, open: opens && open });
        if opens && open {
            websites(lines, &a.sites, ink, 1, &key, opened);
            let rest = a.ms - a.sites.iter().map(|s| s.ms).sum::<i64>();
            lines.extend(remainder(format!("{key} rest"), "New tab and other pages", rest, ink, 1));
        }
    };
    let rest = |i: usize| (f.apps[i].ms, f.apps[i].visits);
    cut(&mut lines, f.apps.len(), MOST_APPS, "app", 0, opened, one, rest);
    lines
}

/// The list of websites, over all browsers.
pub fn sites(f: &Figures, opened: &Opened) -> Vec<Line> {
    let mut lines = Vec::new();
    let one = |lines: &mut Vec<Line>, i: usize| website(lines, &f.sites[i], 0, 0, "site", opened);
    let rest = |i: usize| (f.sites[i].ms, f.sites[i].visits);
    cut(&mut lines, f.sites.len(), MOST_APPS, "site", 0, opened, one, rest);
    lines
}

fn websites(lines: &mut Vec<Line>, all: &[SiteTime], ink: i32, level: i32, above: &str, opened: &Opened) {
    let one = |lines: &mut Vec<Line>, i: usize| website(lines, &all[i], ink, level, above, opened);
    let rest = |i: usize| (all[i].ms, all[i].visits);
    cut(lines, all.len(), MOST_SITES, above, level, opened, one, rest);
}

fn website(lines: &mut Vec<Line>, s: &SiteTime, ink: i32, level: i32, above: &str, opened: &Opened) {
    let key = format!("{above} {}", s.name);
    let opens = !s.parts.is_empty();
    let open = opens && opened.has(&key);
    let (name, visits) = (s.name.clone(), Some(s.visits));
    lines.push(Line { key: key.clone(), name, ms: s.ms, visits, colour: ink, level, opens, open });
    if open {
        for p in &s.parts {
            let name = p.name[s.name.len().min(p.name.len())..].to_owned();
            let key = format!("{key} {name}");
            lines.push(Line { key, name, ms: p.ms, visits: Some(p.visits), colour: ink, level: level + 1, opens: false, open: false });
        }
        let rest = s.ms - s.parts.iter().map(|p| p.ms).sum::<i64>();
        lines.extend(remainder(format!("{key} rest"), "Other pages", rest, ink, level + 1));
    }
}

fn remainder(key: String, name: &str, ms: i64, colour: i32, level: i32) -> Option<Line> {
    let line = Line { key, name: name.into(), ms, visits: None, colour, level, opens: false, open: false };
    (ms >= LEAST_REST).then_some(line)
}

/// At most `most` lines, the last of which stands for all others and opens them.
#[allow(clippy::too_many_arguments)]
fn cut(
    lines: &mut Vec<Line>,
    count: usize,
    most: usize,
    above: &str,
    level: i32,
    opened: &Opened,
    one: impl Fn(&mut Vec<Line>, usize),
    rest: impl Fn(usize) -> (i64, u32),
) {
    let key = format!("{above} others");
    let open = opened.has(&key);
    let shown = if count > most { most - 1 } else { count };
    (0..shown).for_each(|i| one(lines, i));
    if shown < count {
        let (ms, visits) = (shown..count).map(rest).fold((0, 0), |sum, r| (sum.0 + r.0, sum.1 + r.1));
        let name = format!("{} others", count - shown);
        lines.push(Line { key, name, ms, visits: Some(visits), colour: OTHER, level, opens: true, open });
        if open {
            (shown..count).for_each(|i| one(lines, i));
        }
    }
}

/// Opens everything around an app, so that its line is in the list.
pub fn reveal(f: &Figures, i: usize, opened: &mut Opened) -> Option<String> {
    let app = f.apps.get(i)?;
    let key = app_key(app);
    if f.apps.len() > MOST_APPS && i >= MOST_APPS - 1 {
        opened.open("app others");
    }
    if !app.sites.is_empty() {
        opened.open(&key);
    }
    Some(key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usage::{figures::Reach, store::KnownApp};

    const MIN: i64 = 60_000;

    fn site(name: &str, mins: i64, parts: &[(&str, i64)]) -> SiteTime {
        let parts = parts.iter().map(|p| site(p.0, p.1, &[])).collect();
        SiteTime { name: name.into(), ms: mins * MIN, visits: 2, parts }
    }

    fn figures(apps: Vec<(String, i64, Vec<SiteTime>)>) -> Figures {
        let sites = apps.iter().flat_map(|a| a.2.clone()).collect();
        let app = |(name, mins, sites): (String, i64, Vec<SiteTime>)| AppTime {
            app: KnownApp { exe: format!("{name}.exe"), name },
            private: false,
            ms: mins * MIN,
            visits: 1,
            sites,
        };
        let apps = apps.into_iter().map(app).collect();
        Figures { apps, sites, ..Figures::new(Reach::Today, &Reach::Today.days(), Default::default()) }
    }

    fn plain(lines: &[Line]) -> Vec<String> {
        let one = |l: &Line| format!("{}{} {}{}", "- ".repeat(l.level as usize), l.name, l.ms / MIN, if l.opens { " +" } else { "" });
        lines.iter().map(one).collect()
    }

    fn sums_match(lines: &[Line]) {
        for (i, l) in lines.iter().enumerate().filter(|(_, l)| l.open && !l.name.ends_with("others")) {
            let below = lines[i + 1..].iter().take_while(|b| b.level > l.level).filter(|b| b.level == l.level + 1);
            assert_eq!(below.map(|b| b.ms).sum::<i64>(), l.ms, "{}", l.name);
        }
    }

    #[test]
    fn a_browser_opens_to_its_websites_and_they_to_their_parts() {
        let video = site("v.org", 20, &[("v.org/shorts", 12), ("v.org/live/a", 3)]);
        let f = figures(vec![("Chrome".into(), 40, vec![video, site("w.org", 15, &[])]), ("Notes".into(), 5, vec![])]);
        let mut o = Opened::default();
        assert_eq!(plain(&apps(&f, &[2, 3], &o)), ["Chrome 40 +", "Notes 5"]);
        o.turn("app chrome.exe");
        let lines = apps(&f, &[2, 3], &o);
        assert_eq!(plain(&lines), ["Chrome 40 +", "- v.org 20 +", "- w.org 15", "- New tab and other pages 5", "Notes 5"]);
        assert!(lines[..4].iter().all(|l| l.colour == 2) && lines[3].visits.is_none());
        o.turn(&lines[1].key);
        let lines = apps(&f, &[2, 3], &o);
        assert_eq!(plain(&lines)[1..5], ["- v.org 20 +", "- - /shorts 12", "- - /live/a 3", "- - Other pages 5"]);
        sums_match(&lines);
        // The same website in the other list is opened by itself.
        assert_eq!(plain(&sites(&f, &o)), ["v.org 20 +", "w.org 15"]);
        o.turn("app chrome.exe");
        assert_eq!(apps(&f, &[], &o).len(), 2, "closed again");
        o.turn("app notes.exe");
        assert!(!apps(&f, &[], &o)[1].open, "nothing in it");
        let keys: BTreeSet<_> = lines.iter().map(|l| &l.key).collect();
        assert_eq!(keys.len(), lines.len(), "no two alike");
    }

    #[test]
    fn long_lists_end_with_the_others_and_open_there() {
        let f = figures((0..40).map(|i| (format!("app{i}"), 2, vec![])).collect());
        let mut o = Opened::default();
        let lines = apps(&f, &[0, 1, 2, 3, 4], &o);
        assert_eq!((lines.len(), plain(&lines)[29].as_str(), lines[29].visits), (30, "11 others 22 +", Some(11)));
        assert_eq!((lines[4].colour, lines[5].colour, lines[29].colour), (4, OTHER, OTHER));
        assert_eq!(reveal(&f, 35, &mut o).as_deref(), Some("app app35.exe"));
        let lines = apps(&f, &[], &o);
        assert_eq!((lines.len(), lines[36].name.as_str()), (41, "app35"));
        assert_eq!(reveal(&f, 99, &mut o), None);
        let many = figures(vec![("b".into(), 100, (0..15).map(|i| site(&format!("s{i}.org"), 2, &[])).collect())]);
        let key = reveal(&many, 0, &mut o).unwrap();
        let lines = apps(&many, &[], &o);
        assert_eq!((lines.len(), plain(&lines)[10].as_str(), plain(&lines)[11].as_str()), (12, "- 6 others 12 +", "- New tab and other pages 70"));
        o.turn(&format!("{key} others"));
        assert_eq!(apps(&many, &[], &o).len(), 18);
        assert!(apps(&figures(vec![]), &[], &o).is_empty() && sites(&figures(vec![]), &o).is_empty());
    }
}
