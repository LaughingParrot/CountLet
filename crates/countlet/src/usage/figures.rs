//! What the rings and the usage report show, worked out from the database.

use super::store::{KnownApp, Rows};
use crate::win::clock;
use countlet_core::{
    browser::{host, is_within, Shown},
    pages::PageNames,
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
    pub app: KnownApp,
    pub ms: i64,
    pub visits: u32,
    pub sites: Vec<SiteTime>,
    /// The pages of the browser itself, by category.
    pub pages: Vec<SiteTime>,
    /// The time in private windows, if there was any.
    pub private: Option<SiteTime>,
    /// Some of its pages wait for the user to say where their time counts.
    pub unnamed: bool,
}

impl AppTime {
    /// Tells it from all others, also on another day.
    pub fn key(&self) -> String {
        self.app.exe.to_lowercase()
    }

    /// Whether it is known what some of its time went to.
    pub fn has_details(&self) -> bool {
        !self.sites.is_empty() || !self.pages.is_empty() || self.private.is_some()
    }

    /// The time that belongs to nothing with a name.
    pub fn rest(&self) -> i64 {
        self.ms - self.sites.iter().chain(&self.pages).chain(&self.private).map(|s| s.ms).sum::<i64>()
    }
}

/// The time at a website, or at something else that a browser shows.
#[derive(Debug, Clone, PartialEq)]
pub struct SiteTime {
    /// Such as `video.example`, or `video.example/shorts` for a part.
    pub name: String,
    pub ms: i64,
    pub visits: u32,
    /// The parts that the user has named. The rest of the time was on other pages.
    pub parts: Vec<SiteTime>,
}

/// The time under each name, the longest first, only within one app if it is given. `name` leaves out what does not
/// belong here.
fn times<'a>(
    shown: &'a [Shown],
    spans: &[Span],
    stays: &[Stay],
    app: Option<usize>,
    name: impl Fn(&'a Shown) -> Option<&'a str>,
) -> Vec<SiteTime> {
    let names: Vec<Option<&str>> = shown.iter().map(name).collect();
    let mut first: HashMap<&str, usize> = HashMap::new();
    let place: Vec<Option<usize>> =
        names.iter().enumerate().map(|(i, n)| n.map(|n| *first.entry(n).or_insert(i))).collect();
    let mine = stays.iter().filter_map(|s| Some(Stay { site: place[s.site]?, ..s.clone() }));
    let totals = report::site_totals(spans, &mine.collect::<Vec<_>>(), app);
    let time = |t: &Total| SiteTime { name: names[t.id].unwrap_or_default().into(), ms: t.ms, visits: t.visits, parts: Vec::new() };
    totals.iter().map(time).collect()
}

/// Today's time and visits of one name in the lists of websites, see `Shown::key`.
pub fn time_of<'a>(rows: &'a Rows, name: &'a str) -> (i64, u32) {
    let mine = |s: &Shown| is_within(&s.key(), name).then_some(name);
    times(&rows.sites, &rows.spans, &rows.stays, None, mine).first().map_or((0, 0), |t| (t.ms, t.visits))
}

/// The sites with their parts.
fn site_times(shown: &[Shown], spans: &[Span], stays: &[Stay], app: Option<usize>) -> Vec<SiteTime> {
    fn address(s: &Shown) -> Option<&str> {
        if let Shown::Site(name) = s { Some(name) } else { None }
    }
    // A site is the sum of its parts, so all stays count for it as a whole.
    let mut sites = times(shown, spans, stays, app, |s| address(s).map(host));
    for part in times(shown, spans, stays, app, |s| address(s).filter(|a| a.contains('/'))) {
        if let Some(site) = sites.iter_mut().find(|s| s.name == host(&part.name)) {
            site.parts.push(part);
        }
    }
    sites
}

pub const PRIVATE_WINDOWS: &str = "Private windows";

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
    /// `names` says where the time on pages of the browser itself counts.
    pub fn new(reach: Reach, days: &[i64], rows: Rows, names: &PageNames) -> Figures {
        let Rows { apps, sites, mut spans, mut stays } = rows;
        let (from, to) = (days[0], days[days.len() - 1]);
        report::clip(&mut spans, &mut stays, from, to);
        let totals = report::app_totals(&spans);
        let mut timeline = report::timeline(&spans, days[days.len() - 2], to);
        for b in &mut timeline.blocks {
            b.app = b.app.and_then(|a| totals.iter().position(|t| t.id == a));
        }
        let is_unnamed = |s: &Shown| matches!(s, Shown::Page(word) if names.category(word).is_none());
        let app_time = |t: &Total| AppTime {
            app: apps[t.id].clone(),
            ms: t.ms,
            visits: t.visits,
            sites: site_times(&sites, &spans, &stays, Some(t.id)),
            pages: times(&sites, &spans, &stays, Some(t.id), |s| match s {
                Shown::Page(word) => names.category(word).filter(|c| !c.is_empty()),
                _ => None,
            }),
            private: times(&sites, &spans, &stays, Some(t.id), |s| (*s == Shown::Private).then_some(PRIVATE_WINDOWS)).pop(),
            unnamed: stays.iter().any(|s| spans[s.span].app == Some(t.id) && s.stop > s.start && is_unnamed(&sites[s.site])),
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
    fn the_time_of_one_name() {
        let site = |n: &str| Shown::Site(n.into());
        let rows = Rows {
            sites: vec![site("a.org"), site("m.a.org/x"), site("b.org"), Shown::Page("wallet".into()), Shown::Private],
            spans: vec![Span { app: Some(0), start: 0, stop: 10 }],
            stays: (0..5).map(|i| Stay { span: 0, site: i, start: i as i64, stop: i as i64 + 1 }).collect(),
            ..Default::default()
        };
        let time = |name: &str| time_of(&rows, name);
        assert_eq!([time("a.org"), time("m.a.org/x"), time("c.org")], [(2, 1), (1, 1), (0, 0)]);
        assert_eq!([time("page:wallet"), time("private:windows"), time("page:other")], [(1, 1), (1, 1), (0, 0)]);
    }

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
        let stay = |a: i64, b: i64, site| Stay { start: a * 60_000, stop: b * 60_000, span: 1, site };
        let rows = Rows {
            apps: vec![app("unused"), app("a"), app("b")],
            sites: ["newtab", "ntp", "wallet", "flags"].map(|w| Shown::Page(w.into())).into_iter().chain([Shown::Site("x.org".into()), Shown::Private]).collect(),
            spans: vec![span(-1, 1, Some(1)), span(1, 4, Some(2)), span(4, 5, None)],
            stays: vec![
                stay(60, 90, 4),
                stay(90, 100, 0),
                stay(100, 105, 2),
                stay(105, 115, 1),
                stay(115, 120, 3),
                stay(120, 180, 5),
            ],
        };
        let f = Figures::new(Reach::Today, &[0, 24 * HOUR], rows.clone(), &PageNames::default());
        assert_eq!((f.ms, f.visits, f.longest), (4 * HOUR, 2, 5 * HOUR));
        assert_eq!(f.apps.iter().map(AppTime::key).collect::<Vec<_>>(), ["b.exe", "a.exe"]);
        let b = &f.apps[0];
        let plain = |s: &SiteTime| (s.name.clone(), s.ms / 60_000);
        assert_eq!(b.sites.iter().map(plain).collect::<Vec<_>>(), [("x.org".into(), 30)]);
        assert_eq!(b.pages.iter().map(plain).collect::<Vec<_>>(), [("New tab".into(), 20)], "two words for the same page");
        assert_eq!((b.private.as_ref().map(plain), b.rest() / 60_000), (Some((PRIVATE_WINDOWS.into(), 60)), 70));
        assert!(b.unnamed && !f.apps[1].unnamed && !f.apps[1].has_details());
        assert_eq!(f.sites.len(), 1, "nothing else is a website");
        let mut names = PageNames::default();
        names.put("wallet", "Money");
        let named = Figures::new(Reach::Today, &[0, 24 * HOUR], rows, &names);
        assert_eq!(named.apps[0].pages.iter().map(plain).collect::<Vec<_>>(), [("New tab".into(), 20), ("Money".into(), 5)]);
        assert!(!named.apps[0].unnamed);
        assert_eq!(f.days, [(0, 4 * HOUR)]);
        let shown: Vec<_> = f.timeline.blocks.iter().map(|b| b.app).collect();
        assert_eq!(shown, [Some(1), Some(0), None]);
        let empty = Figures::new(Reach::Week, &Reach::Week.days(), Rows::default(), &PageNames::default());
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
        let f = Figures::new(Reach::Today, &[0, 24 * HOUR], rows, &PageNames::default());
        let plain = |s: &SiteTime| (s.name.clone(), s.ms / HOUR, s.visits);
        assert_eq!(f.sites.iter().map(plain).collect::<Vec<_>>(), [("v.org".into(), 7, 1), ("w.org".into(), 1, 1)]);
        let parts = f.sites[0].parts.iter().map(plain).collect::<Vec<_>>();
        assert_eq!(parts, [("v.org/shorts".into(), 2, 2), ("v.org/live".into(), 2, 1)]);
        assert_eq!(f.sites[1].parts[0].name, "w.org/x");
        assert_eq!(f.apps[0].sites, f.sites);
    }
}
