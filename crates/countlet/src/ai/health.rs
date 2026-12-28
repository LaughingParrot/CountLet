//! Sleep, breaks and limits for an AI app, only with a consent of its own.

use super::usage::{day_text, minutes, time_text, weekday};
use crate::usage::{
    nights,
    store::{Fault, Rows, Store},
};
use countlet_core::{
    browser::{is_within, placed, Shown},
    nights::{Night, NightReport},
    report,
    settings::{HealthSettings, Limit, UsageSettings},
};
use serde_json::{json, Value};

/// The nights that begin on these days and are over.
pub fn nights(store: &Store, h: &HealthSettings, days: &[i64], now: i64) -> Result<Vec<NightReport>, Fault> {
    if !h.sleep.on {
        return Ok(Vec::new());
    }
    let plan = h.sleep.schedule();
    let all: Vec<_> = days.windows(2).map(|d| Night::new(d[0], d[1], &plan)).filter(|n| n.is_over(now)).collect();
    nights::report(store, &all)
}

fn night(n: &NightReport) -> Value {
    let sleep = n.sleep.map(|(from, to)| {
        json!({
            "from": time_text(from),
            "to": time_text(to),
            "minutes": minutes(to - from),
            "source": if n.corrected { "corrected by the user" } else { "estimated" },
        })
    });
    json!({
        "evening_of": day_text(n.night.day),
        "planned_from": time_text(n.night.bed),
        "planned_to": time_text(n.night.wake),
        "sleep": sleep,
        "computer_used_in_sleep_time_minutes": minutes(n.used_ms()),
    })
}

/// Whether an AI app may know of this limit. A part of a website that the user has named is for CountLet only.
fn is_told(l: &Limit, u: &UsageSettings) -> bool {
    if l.site {
        !l.name.contains('/') && u.shares(&Shown::from_key(&l.name).unwrap_or_else(|| Shown::Site(l.name.clone())))
    } else {
        !u.is_excepted(&l.name)
    }
}

fn limit(l: &Limit, rows: &Rows) -> Value {
    let ms: i64 = if l.site {
        let exe = |s: &report::Stay| rows.spans.get(s.span).and_then(|s| s.app).map_or("", |a| &rows.apps[a].exe);
        rows.stays.iter().filter(|s| is_within(&placed(&rows.sites[s.site].key(), exe(s)), &l.name)).map(|s| s.stop - s.start).sum()
    } else {
        rows.spans.iter().filter(|s| s.app.is_some_and(|a| rows.apps[a].exe.eq_ignore_ascii_case(&l.name))).map(|s| s.stop - s.start).sum()
    };
    json!({
        (if l.site { "website" } else { "app" }): l.title,
        "minutes": minutes(ms),
        "limit_minutes": l.mins,
        "reached": ms >= i64::from(l.mins) * 60_000,
    })
}

/// `rows` hold only what may be shared.
pub fn summary(days: &[i64], rows: &Rows, nights: &[NightReport], u: &UsageSettings, h: &HealthSettings) -> Value {
    let limits: Vec<_> = h.limits.iter().filter(|l| h.on && is_told(l, u)).collect();
    let each = days.windows(2).map(|d| {
        let mut rows = rows.within(d[0], d[1]);
        report::clip(&mut rows.spans, &mut rows.stays, d[0], d[1]);
        json!({
            "date": day_text(d[0]),
            "weekday": weekday(d[0]),
            "breaks": report::breaks(&rows.spans),
            "longest_without_break_minutes": minutes(report::longest(&rows.spans)),
            "limits": limits.iter().map(|l| limit(l, &rows)).collect::<Vec<_>>(),
        })
    });
    json!({
        "days": each.collect::<Vec<_>>(),
        "nights": nights.iter().map(night).collect::<Vec<_>>(),
        "sleep_schedule": if h.sleep.on { "on" } else { "off" },
        "break_reminder_after_minutes": (h.on && h.break_on).then_some(h.break_mins),
    })
}
