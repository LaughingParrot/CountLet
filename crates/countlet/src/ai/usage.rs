//! The usage of some days for an AI app, with only what the user allows.

use crate::{
    usage::{
        figures::{Figures, Reach, SiteTime},
        store::{Mark, MarkKind, Rows},
    },
    win::clock,
};
use countlet_core::{browser::Shown, pages::PageNames, report, settings::UsageSettings};
use serde_json::{json, Map, Value};

const HOUR: i64 = 3_600_000;
/// Hours of the clock that count as late at night.
const LATE: [u16; 6] = [23, 0, 1, 2, 3, 4];

pub fn time_text(ms: i64) -> String {
    let Some(t) = clock::local(ms) else { return String::new() };
    let (y, m, d, h, min, s) = (t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond);
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{min:02}:{s:02}")
}

pub fn day_text(ms: i64) -> String {
    time_text(ms).chars().take(10).collect()
}

pub fn weekday(ms: i64) -> &'static str {
    let names = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    clock::local(ms).and_then(|t| names.get(usize::from(t.wDayOfWeek))).copied().unwrap_or_default()
}

/// To a tenth.
pub fn minutes(ms: i64) -> f64 {
    (ms as f64 / 6000.0).round() / 10.0
}

/// What a browser showed.
fn site_text<'a>(s: &'a Shown, names: &'a PageNames) -> &'a str {
    match s {
        Shown::Site(name) => name,
        Shown::Page(word) => names.category(word).filter(|c| !c.is_empty()).unwrap_or("browser page"),
        Shown::Private => "private window",
    }
}

/// What was used on these days, for each and for all.
pub fn summary(days: &[i64], rows: &Rows, names: &PageNames) -> Value {
    let one = |part: &[i64]| {
        let (from, to) = (part[0], part[part.len() - 1]);
        let mut rows = rows.within(from, to);
        report::clip(&mut rows.spans, &mut rows.stays, from, to);
        let hours: Vec<i64> = (from..to).step_by(HOUR as usize).chain([to]).collect();
        let hour_of = |ms| clock::local(ms).map_or(0, |t| t.wHour);
        let spent = report::per_part(&rows.spans, &hours);
        let late: i64 = hours.iter().zip(&spent).filter(|(h, _)| LATE.contains(&hour_of(**h))).map(|(_, ms)| ms).sum();
        let mut by_hour = [0u32; 24];
        for start in report::visit_starts(&rows.spans) {
            by_hour[usize::from(hour_of(start)) % 24] += 1;
        }
        let by_hour: Map<String, Value> =
            by_hour.iter().enumerate().filter(|(_, n)| **n > 0).map(|(h, n)| (format!("{h:02}"), (*n).into())).collect();
        let f = Figures::new(Reach::Today, part, rows, names);
        let apps = f.apps.iter().map(|a| {
            let mut app = json!({ "app": a.app.name, "minutes": minutes(a.ms), "visits": a.visits });
            let one = |kind: &str, s: &SiteTime| json!({ kind: s.name, "minutes": minutes(s.ms), "visits": s.visits });
            if !a.sites.is_empty() {
                app["websites"] = a.sites.iter().map(|s| one("site", s)).collect();
            }
            if !a.pages.is_empty() {
                app["browser_pages"] = a.pages.iter().map(|s| one("page", s)).collect();
            }
            if let Some(p) = &a.private {
                app["private_windows"] = json!({ "minutes": minutes(p.ms), "visits": p.visits });
            }
            app
        });
        json!({
            "minutes": minutes(f.ms),
            "visits": f.visits,
            "longest_without_break_minutes": minutes(f.longest),
            "late_night_minutes": minutes(late),
            "visits_by_hour": by_hour,
            "apps": apps.collect::<Vec<_>>(),
        })
    };
    let each = days.windows(2).map(|day| {
        let mut v = one(day);
        v["date"] = day_text(day[0]).into();
        v["weekday"] = weekday(day[0]).into();
        v
    });
    let mut all = json!({ "days": each.collect::<Vec<_>>() });
    if days.len() > 2 {
        all["all_days"] = one(days);
    }
    all
}

/// What happened in this time, in order.
pub fn timeline(from: i64, to: i64, mut rows: Rows, marks: Vec<Mark>, u: &UsageSettings, skip: usize, limit: usize) -> Value {
    report::clip(&mut rows.spans, &mut rows.stays, from, to);
    let mut all: Vec<(i64, Value)> = Vec::new();
    let mut place = vec![None; rows.spans.len()];
    for (i, s) in rows.spans.iter().enumerate().filter(|(_, s)| s.stop > s.start) {
        let name = s.app.map_or("not recorded", |a| &rows.apps[a].name);
        place[i] = Some(all.len());
        all.push((s.start, json!({ "what": "in front", "app": name, "from": time_text(s.start), "to": time_text(s.stop) })));
    }
    for s in rows.stays.iter().filter(|s| s.stop > s.start) {
        let Some(entry) = place[s.span].map(|p| &mut all[p].1) else { continue };
        if entry.get("websites").is_none() {
            entry["websites"] = json!([]);
        }
        let site = json!({ "site": site_text(&rows.sites[s.site], &u.pages), "from": time_text(s.start), "to": time_text(s.stop) });
        if let Some(sites) = entry["websites"].as_array_mut() {
            sites.push(site);
        }
    }
    for m in marks {
        let entry = match m.kind {
            MarkKind::Opened(app) | MarkKind::Closed(app) if u.is_excepted(&app.exe) => continue,
            MarkKind::Opened(app) => json!({ "what": "opened", "app": app.name, "at": time_text(m.at) }),
            MarkKind::Closed(app) => json!({ "what": "closed", "app": app.name, "at": time_text(m.at) }),
            MarkKind::Locked(end) => json!({ "what": "locked", "from": time_text(m.at), "to": end.map(time_text) }),
            MarkKind::Asleep(end) => json!({ "what": "asleep", "from": time_text(m.at), "to": end.map(time_text) }),
        };
        all.push((m.at, entry));
    }
    // What is at the same moment keeps its order.
    all.sort_by_key(|(at, _)| *at);
    let count = all.len();
    let shown: Vec<Value> = all.into_iter().skip(skip).take(limit).map(|(_, v)| v).collect();
    let end = skip.saturating_add(shown.len());
    let next = (end < count && !shown.is_empty()).then_some(end);
    json!({ "entries": shown, "count": count, "next_offset": next })
}
