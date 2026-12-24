//! What the rings and the usage report show, worked out from the database.

use super::store::{KnownApp, Rows};
use crate::win::clock;
use countlet_core::{
    browser::{host, private_name, Shown},
    report::{self, Span, Stay, Timeline, Total},
};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Reach {
    #[default]
    Today,
    /// Today and the six days before.
    Week,
}

impl Reach {
    /// The midnights around its days.
    pub fn days(self) -> Vec<i64> {
        let mut days = vec![clock::next_day(), clock::day_start()];
        if self == Reach::Week {
            for _ in 0..6 {
                days.push(clock::day_before(days[days.len() - 1]));
            }
        }
        days.reverse();
        days
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AppTime {
    /// The private windows of a browser are an app of their own.
    pub app: KnownApp,
    pub private: bool,
    pub ms: i64,
    pub visits: u32,
    pub sites: Vec<SiteTime>,
}

impl AppTime {
    /// Tells it from all others, also on another day.
    pub fn key(&self) -> String {
        self.app.exe.to_lowercase() + if self.private { " private" } else { "" }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SiteTime {
    /// Such as `video.example`, or `video.example/shorts` for a part.
    pub name: String,
    pub ms: i64,
    pub visits: u32,
    /// The parts that the user has named. The rest of the time was on other pages.
    pub parts: Vec<SiteTime>,
}

/// The sites with their parts, the longest first, only within one app if it is given.
fn site_times(names: &[Shown], spans: &[Span], stays: &[Stay], app: Option<usize>) -> Vec<SiteTime> {
    let name = |i: usize| match &names[i] {
        Shown::Site(name) => name.as_str(),
        Shown::Private => "",
    };
    // A site is the sum of its parts, so all stays count for it as a whole.
    let mut first: HashMap<&str, usize> = HashMap::new();
    let whole: Vec<usize> = (0..names.len()).map(|i| *first.entry(host(name(i))).or_insert(i)).collect();
    let all: Vec<Stay> = stays.iter().map(|s| Stay { site: whole[s.site], ..s.clone() }).collect();
    let time = |t: &Total, name: &str| SiteTime { name: name.into(), ms: t.ms, visits: t.visits, parts: Vec::new() };
    let totals = report::site_totals(spans, stays, app);
    let mut sites = report::site_totals(spans, &all, app).iter().map(|t| time(t, host(name(t.id)))).collect::<Vec<_>>();
    for part in totals.iter().filter(|t| name(t.id).contains('/')) {
        if let Some(site) = sites.iter_mut().find(|s| s.name == host(name(part.id))) {
            site.parts.push(time(part, name(part.id)));
        }
    }
    sites
}

#[derive(Debug, Clone, PartialEq)]
pub struct Figures {
    pub reach: Reach,
    /// All apps with time, the longest first.
    pub apps: Vec<AppTime>,
    pub sites: Vec<SiteTime>,
    pub ms: i64,
    pub visits: u32,
    /// The longest time without a break.
    pub longest: i64,
    /// Start and time of each day.
    pub days: Vec<(i64, i64)>,
    /// The last day. Its blocks point into `apps`.
    pub timeline: Timeline,
}

impl Figures {
    pub fn new(reach: Reach, days: &[i64], rows: Rows) -> Figures {
        let Rows { mut apps, sites, mut spans, mut stays } = rows;
        let (from, to) = (days[0], days[days.len() - 1]);
        report::clip(&mut spans, &mut stays, from, to);
        let recorded = apps.len();
        let mut private = HashMap::new();
        report::set_apart(&mut spans, &mut stays, |app, site| {
            (sites[site] == Shown::Private).then(|| {
                *private.entry(app).or_insert_with(|| {
                    let KnownApp { exe, name } = apps[app].clone();
                    apps.push(KnownApp { name: private_name(&exe, &name), exe });
                    apps.len() - 1
                })
            })
        });
        let totals = report::app_totals(&spans);
        let mut timeline = report::timeline(&spans, days[days.len() - 2], to);
        for b in &mut timeline.blocks {
            b.app = b.app.and_then(|a| totals.iter().position(|t| t.id == a));
        }
        let app_time = |t: &Total| AppTime {
            app: apps[t.id].clone(),
            private: t.id >= recorded,
            ms: t.ms,
            visits: t.visits,
            sites: site_times(&sites, &spans, &stays, Some(t.id)),
        };
        Figures {
            reach,
            ms: totals.iter().map(|t| t.ms).sum(),
            visits: totals.iter().map(|t| t.visits).sum(),
            longest: report::longest(&spans),
            days: days.iter().copied().zip(report::per_part(&spans, days)).collect(),
            sites: site_times(&sites, &spans, &stays, None),
            apps: totals.iter().map(app_time).collect(),
            timeline,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use countlet_core::report::{Span, Stay};

    const HOUR: i64 = 3_600_000;

    #[test]
    fn the_days_follow_each_other() {
        let week = Reach::Week.days();
        assert_eq!(week.len(), 8);
        assert_eq!(week[6..], Reach::Today.days()[..]);
        assert!(week.windows(2).all(|w| (23..=25).contains(&((w[1] - w[0]) / HOUR))));
    }

    #[test]
    fn figures_of_a_day() {
        let app = |n: &str| KnownApp { exe: format!("{n}.exe"), name: n.into() };
        let span = |a, b, app| Span { start: a * HOUR, stop: b * HOUR, app };
        let rows = Rows {
            apps: vec![app("unused"), app("a"), app("b")],
            sites: vec![Shown::Site("x.org".into()), Shown::Private],
            spans: vec![span(-1, 1, Some(1)), span(1, 4, Some(2)), span(4, 5, None)],
            stays: vec![
                Stay { start: HOUR, stop: 2 * HOUR, span: 1, site: 0 },
                Stay { start: 2 * HOUR, stop: 4 * HOUR, span: 1, site: 1 },
            ],
        };
        let f = Figures::new(Reach::Today, &[0, 24 * HOUR], rows);
        assert_eq!((f.ms, f.visits, f.longest), (4 * HOUR, 3, 5 * HOUR));
        assert_eq!(f.apps.iter().map(|a| a.app.name.as_str()).collect::<Vec<_>>(), ["Private Window (b)", "a", "b"]);
        assert_eq!(f.apps.iter().map(AppTime::key).collect::<Vec<_>>(), ["b.exe private", "a.exe", "b.exe"]);
        assert_eq!((f.apps[0].sites.len(), f.apps[1].sites.len(), f.sites.len()), (0, 0, 1), "a private window is no website");
        assert_eq!((f.apps[2].sites[0].name.as_str(), f.apps[2].sites[0].ms), ("x.org", HOUR));
        assert_eq!(f.days, [(0, 4 * HOUR)]);
        let shown: Vec<_> = f.timeline.blocks.iter().map(|b| b.app).collect();
        assert_eq!(shown, [Some(1), Some(2), Some(0), None]);
        let empty = Figures::new(Reach::Week, &Reach::Week.days(), Rows::default());
        assert_eq!((empty.ms, empty.days.len(), empty.apps.len()), (0, 7, 0));
    }

    #[test]
    fn a_website_is_the_sum_of_its_named_parts_and_the_rest() {
        let site = |n: &str| Shown::Site(n.into());
        let stay = |a, b, site| Stay { start: a * HOUR, stop: b * HOUR, span: 0, site };
        let rows = Rows {
            apps: vec![KnownApp { exe: "a.exe".into(), name: "a".into() }],
            // Only a part of the last one was ever seen.
            sites: vec![site("v.org/shorts"), site("v.org"), site("v.org/live"), site("w.org/x")],
            spans: vec![Span { start: 0, stop: 12 * HOUR, app: Some(0) }],
            stays: vec![stay(0, 1, 0), stay(1, 4, 1), stay(4, 6, 2), stay(6, 7, 0), stay(7, 8, 3)],
        };
        let f = Figures::new(Reach::Today, &[0, 24 * HOUR], rows);
        let plain = |s: &SiteTime| (s.name.clone(), s.ms / HOUR, s.visits);
        assert_eq!(f.sites.iter().map(plain).collect::<Vec<_>>(), [("v.org".into(), 7, 1), ("w.org".into(), 1, 1)]);
        let parts = f.sites[0].parts.iter().map(plain).collect::<Vec<_>>();
        assert_eq!(parts, [("v.org/shorts".into(), 2, 2), ("v.org/live".into(), 2, 1)]);
        assert_eq!(f.sites[1].parts[0].name, "w.org/x");
        assert_eq!(f.apps[0].sites, f.sites);
    }
}
