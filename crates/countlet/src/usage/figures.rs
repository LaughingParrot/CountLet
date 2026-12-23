//! What the rings and the usage report show, worked out from the database.

use super::store::{KnownApp, Rows};
use crate::win::clock;
use countlet_core::{
    browser::Shown,
    report::{self, Timeline, Total},
};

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
}

#[derive(Debug, Clone, PartialEq)]
pub struct SiteTime {
    pub site: Shown,
    pub ms: i64,
    pub visits: u32,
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
        let Rows { apps, sites, mut spans, mut stays } = rows;
        let (from, to) = (days[0], days[days.len() - 1]);
        report::clip(&mut spans, &mut stays, from, to);
        let site_times = |app| {
            let time = |t: &Total| SiteTime { site: sites[t.id].clone(), ms: t.ms, visits: t.visits };
            report::site_totals(&spans, &stays, app).iter().map(time).collect::<Vec<_>>()
        };
        let totals = report::app_totals(&spans);
        let mut timeline = report::timeline(&spans, days[days.len() - 2], to);
        for b in &mut timeline.blocks {
            b.app = b.app.and_then(|a| totals.iter().position(|t| t.id == a));
        }
        Figures {
            reach,
            ms: totals.iter().map(|t| t.ms).sum(),
            visits: totals.iter().map(|t| t.visits).sum(),
            longest: report::longest(&spans),
            days: days.iter().copied().zip(report::per_part(&spans, days)).collect(),
            sites: site_times(None),
            apps: totals
                .iter()
                .map(|t| AppTime { app: apps[t.id].clone(), ms: t.ms, visits: t.visits, sites: site_times(Some(t.id)) })
                .collect(),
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
        assert_eq!((f.ms, f.visits, f.longest), (4 * HOUR, 2, 5 * HOUR));
        assert_eq!(f.apps.iter().map(|a| a.app.name.as_str()).collect::<Vec<_>>(), ["b", "a"]);
        assert_eq!(f.apps[0].sites.iter().map(|s| s.site.clone()).collect::<Vec<_>>(), [Shown::Private, Shown::Site("x.org".into())]);
        assert!(f.apps[1].sites.is_empty());
        assert_eq!(f.days, [(0, 4 * HOUR)]);
        let shown: Vec<_> = f.timeline.blocks.iter().map(|b| b.app).collect();
        assert_eq!(shown, [Some(1), Some(0), None]);
        let empty = Figures::new(Reach::Week, &Reach::Week.days(), Rows::default());
        assert_eq!((empty.ms, empty.days.len(), empty.apps.len()), (0, 7, 0));
    }
}
