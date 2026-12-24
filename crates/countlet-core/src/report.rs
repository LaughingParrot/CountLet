//! Turns recorded periods into what the rings, the usage report and an AI app show.

use std::{collections::HashMap, f64::consts::TAU};

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
/// A shorter time away from the computer is no break.
pub const BREAK: i64 = 5 * MINUTE;
/// Apps with a colour of their own. The rest is "Other".
pub const TOP: usize = 5;
/// Columns of the timeline, each about two points wide.
const COLUMNS: usize = 268;
const LEAST_HOURS: i64 = 8;
const MOST_MARKS: i64 = 9;
/// A slice is never thinner than this part of the ring, or it could not be seen or pointed at.
const THINNEST: f64 = 0.018;

/// One time in front. `app` is a place in the list of apps, or nothing for "not recorded".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub start: i64,
    pub stop: i64,
    pub app: Option<usize>,
}

/// A site shown during a span. `site` is a place in the list of sites.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stay {
    pub start: i64,
    pub stop: i64,
    /// The place of its span.
    pub span: usize,
    pub site: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Total {
    /// The place of the app or site.
    pub id: usize,
    pub ms: i64,
    pub visits: u32,
}

/// A coloured piece of the timeline. Places go from 0 to 1.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub from: f32,
    pub to: f32,
    pub app: Option<usize>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Timeline {
    /// The times at both ends.
    pub start: i64,
    pub stop: i64,
    pub blocks: Vec<Block>,
    /// Full hours, with their places.
    pub marks: Vec<(f32, i64)>,
}

/// Orders the spans and keeps only what lies between two times. Nothing counts twice,
/// even where a change of the clock made spans overlap.
pub fn clip(spans: &mut [Span], stays: &mut [Stay], from: i64, to: i64) {
    let mut end = from;
    for s in spans.iter_mut() {
        s.start = s.start.clamp(end, to.max(end));
        s.stop = s.stop.clamp(s.start, to.max(s.start));
        end = s.stop;
    }
    for s in stays.iter_mut() {
        let (low, high) = spans.get(s.span).map_or((0, 0), |p| (p.start, p.stop));
        s.start = s.start.clamp(low, high);
        s.stop = s.stop.clamp(s.start, high);
    }
}

/// Makes an app of its own of the time at some sites, wherever it lies. `own` gives the place of that app, or nothing
/// for a site that belongs to the app around it. The spans must be in order.
pub fn set_apart(spans: &mut Vec<Span>, stays: &mut Vec<Stay>, mut own: impl FnMut(usize, usize) -> Option<usize>) {
    let mut of: HashMap<usize, Vec<Stay>> = HashMap::new();
    for s in stays.drain(..) {
        of.entry(s.span).or_default().push(s);
    }
    for (i, s) in std::mem::take(spans).into_iter().enumerate() {
        let mut inside = of.remove(&i).unwrap_or_default();
        inside.sort_by_key(|s| s.start);
        let mut at = s.start;
        // These belong to the piece of the app that is not finished yet.
        let mut open = Vec::new();
        for stay in inside {
            let other = s.app.and_then(|app| own(app, stay.site));
            let Some(other) = other else {
                open.push(stay);
                continue;
            };
            let from = stay.start.max(at);
            if stay.stop <= from {
                continue;
            }
            if from > at {
                stays.extend(open.drain(..).map(|o| Stay { span: spans.len(), ..o }));
                spans.push(Span { start: at, stop: from, app: s.app });
            }
            open.clear();
            spans.push(Span { start: from, stop: stay.stop, app: Some(other) });
            at = stay.stop;
        }
        if at < s.stop || at == s.start {
            stays.extend(open.into_iter().map(|o| Stay { span: spans.len(), ..o }));
            spans.push(Span { start: at, stop: s.stop, app: s.app });
        }
    }
}

fn add(all: &mut HashMap<usize, Total>, id: usize, ms: i64, visit: bool) {
    let t = all.entry(id).or_insert(Total { id, ms: 0, visits: 0 });
    t.ms += ms;
    t.visits += u32::from(visit);
}

/// The longest first. What is equal keeps the order of the list.
fn ordered(all: HashMap<usize, Total>) -> Vec<Total> {
    let mut all: Vec<_> = all.into_values().collect();
    all.sort_by_key(|t| (std::cmp::Reverse(t.ms), t.id));
    all
}

/// Time and visits of each app. Coming back to the same app after a break is no new visit.
pub fn app_totals(spans: &[Span]) -> Vec<Total> {
    let mut all = HashMap::new();
    let mut before = None;
    for s in spans.iter().filter(|s| s.stop > s.start) {
        if let Some(app) = s.app {
            add(&mut all, app, s.stop - s.start, before != Some(app));
        }
        before = s.app;
    }
    ordered(all)
}

/// When each visit of `app_totals` began.
pub fn visit_starts(spans: &[Span]) -> Vec<i64> {
    let mut before = None;
    let used = spans.iter().filter(|s| s.stop > s.start);
    used.filter(|s| std::mem::replace(&mut before, s.app) != s.app && s.app.is_some()).map(|s| s.start).collect()
}

/// Time and visits of each site, only within one app if it is given.
pub fn site_totals(spans: &[Span], stays: &[Stay], app: Option<usize>) -> Vec<Total> {
    let mut all = HashMap::new();
    let mut before: Option<&Stay> = None;
    for s in stays.iter().filter(|s| s.stop > s.start && s.span < spans.len()) {
        let went_on = before.is_some_and(|b| {
            let between = spans.get(b.span..=s.span).unwrap_or_default();
            let stayed = between.iter().all(|p| p.app == spans[s.span].app || p.stop <= p.start);
            // Within one span, a gap is a page without a site.
            b.site == s.site && stayed && (b.span != s.span || b.stop == s.start)
        });
        if app.is_none() || spans[s.span].app == app {
            add(&mut all, s.site, s.stop - s.start, !went_on);
        }
        before = Some(s);
    }
    ordered(all)
}

/// The longest time at the computer without a break. "No data" is time at the computer too.
pub fn longest(spans: &[Span]) -> i64 {
    let (mut best, mut start, mut end) = (0, 0, i64::MIN / 2);
    for s in spans.iter().filter(|s| s.stop > s.start) {
        if s.start - end >= BREAK {
            start = s.start;
        }
        end = s.stop;
        best = best.max(end - start);
    }
    best
}

/// Recorded time in each of the parts between the given times.
pub fn per_part(spans: &[Span], edges: &[i64]) -> Vec<i64> {
    let in_part = |a: i64, b: i64| {
        let recorded = spans.iter().filter(|s| s.app.is_some());
        recorded.map(|s| (s.stop.min(b) - s.start.max(a)).max(0)).sum()
    };
    edges.windows(2).map(|w| in_part(w[0], w[1])).collect()
}

/// The day that begins at `day`. Each column shows the app that had most of it.
pub fn timeline(spans: &[Span], day: i64, day_end: i64) -> Timeline {
    let used = || spans.iter().filter(|s| s.stop > s.start);
    let (Some(first), Some(last)) = (used().next(), used().next_back()) else { return Timeline::default() };
    let most = ((day_end - day) as f64 / HOUR as f64).ceil() as i64;
    let mut low = ((first.start - day) / HOUR).max(0);
    let mut high = ((last.stop - day + HOUR - 1) / HOUR).min(most);
    high = high.max((low + LEAST_HOURS).min(most));
    low = low.min((high - LEAST_HOURS).max(0));
    let (start, stop) = (day + low * HOUR, day + high * HOUR);
    let width = (stop - start) as f64 / COLUMNS as f64;

    let mut columns: Vec<HashMap<Option<usize>, f64>> = vec![HashMap::new(); COLUMNS];
    for s in used() {
        let (a, b) = ((s.start - start) as f64 / width, (s.stop - start) as f64 / width);
        for (i, column) in columns.iter_mut().enumerate().take(b.ceil().max(0.0) as usize).skip(a.max(0.0) as usize) {
            *column.entry(s.app).or_default() += b.min(i as f64 + 1.0) - a.max(i as f64);
        }
    }
    let mut blocks: Vec<Block> = Vec::new();
    for (i, column) in columns.iter().enumerate() {
        let most = column.iter().max_by(|a, b| a.1.total_cmp(b.1).then(b.0.cmp(a.0)));
        let Some((&app, _)) = most.filter(|_| column.values().sum::<f64>() >= 0.1) else { continue };
        let (from, to) = (i as f32 / COLUMNS as f32, (i + 1) as f32 / COLUMNS as f32);
        match blocks.last_mut().filter(|b| b.app == app && b.to == from) {
            Some(b) => b.to = to,
            None => blocks.push(Block { from, to, app }),
        }
    }
    let step = (high - low + MOST_MARKS - 1) / MOST_MARKS;
    let marks = (low..high).step_by(step.max(1) as usize);
    let marks = marks.map(|h| ((h - low) as f32 / (high - low) as f32, day + h * HOUR)).collect();
    Timeline { start, stop, blocks, marks }
}

/// Start and length of each slice, as parts of the ring. Empty ones have no length.
pub fn slices(parts: &[i64]) -> Vec<(f32, f32)> {
    let total: i64 = parts.iter().map(|p| p.max(&0)).sum();
    let share = |p: i64| if total > 0 { p.max(0) as f64 / total as f64 } else { 0.0 };
    let wide = |s: f64| if s > 0.0 { s.max(THINNEST) } else { 0.0 };
    // What the thin ones gained is taken from the others.
    let big: f64 = parts.iter().map(|p| share(*p)).filter(|s| *s > THINNEST).sum();
    let thin: f64 = parts.iter().map(|p| share(*p)).filter(|s| *s <= THINNEST).map(wide).sum();
    let mut at = 0.0;
    let place = |p: &i64| {
        let s = share(*p);
        let length = if s > THINNEST { s / big * (1.0 - thin) } else { wide(s) };
        let start = at;
        at += length;
        (start as f32, length as f32)
    };
    parts.iter().map(place).collect()
}

/// The slice at a place, seen from the middle of a ring whose slices go clockwise from the top.
pub fn slice_at(slices: &[(f32, f32)], x: f32, y: f32, inner: f32, outer: f32) -> Option<usize> {
    let distance = x.hypot(y);
    if !(inner..=outer).contains(&distance) {
        return None;
    }
    let turn = (f64::from(x).atan2(f64::from(-y)) / TAU).rem_euclid(1.0) as f32;
    slices.iter().position(|(start, length)| *length > 0.0 && (*start..start + length).contains(&turn))
}

/// "22%". Never 0 or 100 for something that is only close to it.
pub fn percent(part: i64, total: i64) -> String {
    if part <= 0 || total <= 0 {
        return "0%".into();
    }
    match (part as f64 / total as f64 * 100.0).round() as i64 {
        0 => "< 1%".into(),
        100 if part < total => "> 99%".into(),
        n => format!("{n}%"),
    }
}

/// "1 h 24 min", or "45 s" for less than a minute.
pub fn length(ms: i64) -> String {
    let minutes = ms.max(0) / MINUTE;
    match (minutes / 60, minutes % 60) {
        (0, 0) if ms > 0 => format!("{} s", (ms / 1000).max(1)),
        (0, m) => format!("{m} min"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// "47 visits".
pub fn visits(n: u32) -> String {
    format!("{n} visit{}", if n == 1 { "" } else { "s" })
}

/// Gives each app one of the colours, and lets it keep that one wherever it is shown.
#[derive(Debug, Default)]
pub struct Colours(HashMap<String, usize>);

impl Colours {
    /// The colours of the apps that are shown together, at most `TOP`.
    pub fn of(&mut self, apps: &[&str]) -> Vec<usize> {
        let mut taken = [false; TOP];
        let mut kept: Vec<Option<usize>> = Vec::new();
        for app in apps.iter().take(TOP) {
            let old = self.0.get(&app.to_lowercase()).copied().filter(|c| !taken[*c]);
            if let Some(c) = old {
                taken[c] = true;
            }
            kept.push(old);
        }
        let mut free = (0..TOP).filter(|c| !taken[*c]).collect::<Vec<_>>().into_iter();
        let all: Vec<usize> = kept.into_iter().map(|c| c.or_else(|| free.next()).unwrap_or(0)).collect();
        self.0.extend(apps.iter().zip(&all).map(|(app, c)| (app.to_lowercase(), *c)));
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 24 * HOUR;

    fn span(start: i64, stop: i64, app: usize) -> Span {
        Span { start: start * MINUTE, stop: stop * MINUTE, app: Some(app) }
    }

    fn hidden(start: i64, stop: i64) -> Span {
        Span { app: None, ..span(start, stop, 0) }
    }

    fn stay(start: i64, stop: i64, span: usize, site: usize) -> Stay {
        Stay { start: start * MINUTE, stop: stop * MINUTE, span, site }
    }

    fn plain(all: &[Total]) -> Vec<(usize, i64, u32)> {
        all.iter().map(|t| (t.id, t.ms / MINUTE, t.visits)).collect()
    }

    #[test]
    fn time_and_visits_of_apps() {
        // The second time in app 0 follows a break, so it is the same visit.
        let spans = [span(0, 10, 0), span(20, 25, 0), span(25, 60, 1), span(60, 61, 0), hidden(61, 70), span(70, 71, 0)];
        assert_eq!(plain(&app_totals(&spans)), [(1, 35, 1), (0, 17, 3)]);
        assert_eq!(visit_starts(&spans).len(), 4, "as many as the visits");
        assert!(app_totals(&[]).is_empty());
        assert!(app_totals(&[span(5, 5, 0)]).is_empty(), "without length");
    }

    #[test]
    fn private_time_is_an_app_of_its_own() {
        // App 0 is a browser, site 9 its private windows.
        let mut spans = vec![span(0, 30, 0), span(30, 40, 1), span(40, 50, 0), hidden(50, 60), span(60, 60, 0)];
        let mut stays = vec![
            stay(0, 10, 0, 7),
            stay(10, 15, 0, 9),
            stay(20, 30, 0, 8),
            stay(40, 50, 2, 9), // all of it
            stay(52, 55, 3, 9), // an app that is not known
        ];
        set_apart(&mut spans, &mut stays, |app, site| (site == 9).then_some(app + 100));
        let whole = [
            span(0, 10, 0), span(10, 15, 100), span(15, 30, 0), span(30, 40, 1), span(40, 50, 100), hidden(50, 60),
            span(60, 60, 0),
        ];
        assert_eq!(spans, whole);
        assert_eq!(stays, [stay(0, 10, 0, 7), stay(20, 30, 2, 8), stay(52, 55, 5, 9)]);
        assert_eq!(plain(&app_totals(&spans)), [(0, 25, 2), (100, 15, 2), (1, 10, 1)]);
        // Nothing private: nothing changes. Times that overlap never count twice.
        let before = (spans.clone(), stays.clone());
        set_apart(&mut spans, &mut stays, |_, _| None);
        assert_eq!((spans, stays), before);
        let (mut spans, mut stays) = (vec![span(0, 10, 0)], vec![stay(0, 6, 0, 9), stay(4, 8, 0, 9), stay(5, 7, 0, 9)]);
        set_apart(&mut spans, &mut stays, |_, _| Some(1));
        assert_eq!(spans, [span(0, 6, 1), span(6, 8, 1), span(8, 10, 0)]);
    }

    #[test]
    fn only_the_wanted_time_counts_and_never_twice() {
        let mut spans = [span(-10, 5, 0), span(3, 8, 1), span(8, 90, 0)];
        let mut stays = [stay(-10, 2, 0, 0), stay(50, 90, 2, 0), stay(1, 2, 9, 0)];
        clip(&mut spans, &mut stays, 0, 60 * MINUTE);
        assert_eq!(spans, [span(0, 5, 0), span(5, 8, 1), span(8, 60, 0)]);
        assert_eq!(stays[..2], [stay(0, 2, 0, 0), stay(50, 60, 2, 0)]);
        assert_eq!(stays[2].start, stays[2].stop, "its span is unknown");
        let mut late = [span(100, 110, 0)];
        clip(&mut late, &mut [], 0, 60 * MINUTE);
        assert_eq!(late[0].start, late[0].stop);
    }

    #[test]
    fn time_and_visits_of_sites() {
        let spans = [span(0, 30, 0), span(30, 40, 1), span(40, 50, 0), span(60, 70, 0)];
        let stays = [
            stay(0, 10, 0, 7),
            stay(10, 12, 0, 7), // another page of the same site
            stay(12, 20, 0, 8),
            stay(25, 30, 0, 8), // a page without a site came between
            stay(40, 50, 2, 8), // another app came between
            stay(60, 70, 3, 8), // only a break came between
        ];
        assert_eq!(plain(&site_totals(&spans, &stays, None)), [(8, 33, 3), (7, 12, 1)]);
        assert_eq!(plain(&site_totals(&spans, &stays, Some(1))), []);
        assert_eq!(site_totals(&spans, &stays, Some(0)).len(), 2);
    }

    #[test]
    fn the_longest_time_without_a_break() {
        assert_eq!(longest(&[]), 0);
        // Four minutes are no break, five are.
        let spans = [span(0, 30, 0), span(34, 60, 1), span(65, 100, 0), hidden(100, 120), span(125, 130, 0)];
        assert_eq!(longest(&spans) / MINUTE, 60);
        assert_eq!(longest(&spans[2..4]) / MINUTE, 55);
    }

    #[test]
    fn days() {
        let spans = [span(0, 30, 0), hidden(30, 50), span(50, 90, 1)];
        assert_eq!(per_part(&spans, &[0, 60 * MINUTE, 120 * MINUTE, 180 * MINUTE]), [40 * MINUTE, 30 * MINUTE, 0]);
        assert!(per_part(&spans, &[0]).is_empty());
    }

    #[test]
    fn a_day_on_the_timeline() {
        let nine = 9 * 60;
        let t = timeline(&[span(nine + 5, nine + 65, 0), span(nine + 65, nine + 66, 1), hidden(nine + 70, nine + 120)], 0, DAY);
        assert_eq!((t.start, t.stop), (9 * HOUR, 17 * HOUR), "at least eight hours");
        assert_eq!(t.marks.len(), 8);
        assert_eq!(t.marks[1], (0.125, 10 * HOUR));
        assert_eq!(t.blocks.iter().map(|b| b.app).collect::<Vec<_>>(), [Some(0), Some(1), None]);
        assert!(t.blocks.windows(2).all(|w| w[0].to <= w[1].from));
        // Late in the evening the eight hours reach back.
        let t = timeline(&[span(23 * 60, 24 * 60, 0)], 0, DAY);
        assert_eq!((t.start, t.stop), (16 * HOUR, DAY));
        assert_eq!(t.blocks.last().unwrap().to, 1.0);
        let t = timeline(&[span(0, 24 * 60, 0)], 0, DAY);
        assert_eq!((t.marks.len(), t.blocks.len()), (8, 1));
        assert_eq!(timeline(&[], 0, DAY), Timeline::default());
        // The longest and the shortest day of the year.
        for hours in [23, 25] {
            let t = timeline(&[span(0, hours * 60, 0)], 0, hours * HOUR);
            assert_eq!(t.stop, hours * HOUR);
        }
    }

    #[test]
    fn thousands_of_short_visits_stay_few_blocks() {
        let spans: Vec<_> = (0..20_000).map(|i| Span { start: i * 4000, stop: i * 4000 + 4000, app: Some(i as usize % 9) }).collect();
        let t = timeline(&spans, 0, DAY);
        assert!(!t.blocks.is_empty() && t.blocks.len() <= COLUMNS);
    }

    #[test]
    fn slices_fill_the_ring() {
        let s = slices(&[50, 30, 20]);
        assert_eq!(s, [(0.0, 0.5), (0.5, 0.3), (0.8, 0.2)]);
        let s = slices(&[1_000_000, 1, 0]);
        assert!((s[1].1 - THINNEST as f32).abs() < 1e-6 && s[2].1 == 0.0);
        assert!((s[0].1 + s[1].1 - 1.0).abs() < 1e-6);
        assert_eq!(slices(&[7]), [(0.0, 1.0)]);
        assert_eq!(slices(&[0, 0]), [(0.0, 0.0); 2]);
        assert!(slices(&[]).is_empty());
    }

    #[test]
    fn pointing_at_a_slice() {
        let s = slices(&[25, 0, 25, 50]);
        for (x, y, want) in [
            (1.0, -10.0, Some(0)),
            (10.0, 1.0, Some(2)),
            (-10.0, 0.0, Some(3)),
            (-0.1, -10.0, Some(3)),
            (0.0, -5.0, None),
            (0.0, -20.0, None),
        ] {
            assert_eq!(slice_at(&s, x, y, 8.0, 12.0), want, "{x} {y}");
        }
        assert_eq!(slice_at(&[], 0.0, 10.0, 8.0, 12.0), None);
    }

    #[test]
    fn texts() {
        let shares = [(0, 10), (1, 1000), (22, 100), (999, 1000), (5, 5), (5, 0)].map(|(p, t)| percent(p, t));
        assert_eq!(shares, ["0%", "< 1%", "22%", "> 99%", "100%", "0%"]);
        let lengths = [0, 1, MINUTE, 84 * MINUTE, 26 * HOUR].map(length);
        assert_eq!(lengths, ["0 min", "1 s", "1 min", "1 h 24 min", "26 h 0 min"]);
        assert_eq!([1, 2].map(visits), ["1 visit", "2 visits"]);
    }

    #[test]
    fn an_app_keeps_its_colour() {
        let mut c = Colours::default();
        assert_eq!(c.of(&["a", "b", "c", "d", "e"]), [0, 1, 2, 3, 4]);
        assert_eq!(c.of(&["E", "f", "a"]), [4, 1, 0], "f takes one that is not in sight");
        // b and f had the same one. The first in sight keeps it.
        assert_eq!(c.of(&["b", "f"]), [1, 0]);
        assert_eq!(c.of(&["a", "b", "c", "d", "e", "g", "h"]).len(), TOP);
        assert!(c.of(&[]).is_empty());
    }
}
