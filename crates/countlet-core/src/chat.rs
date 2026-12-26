//! Usage as text for the message box of an AI chat. The browser extension asks for it when the user wants that,
//! shows it, and puts it into the message box. Nothing is sent by CountLet or the extension.

use crate::{
    mcp::date,
    report::{length, visits},
};
use serde::Deserialize;
use serde_json::{json, Value};

/// Of one day, and of one app. The rest is told as one line, so that a message stays readable.
const MOST_APPS: usize = 15;
const MOST_SITES: usize = 8;
/// Of each day of several.
const FEW_APPS: usize = 5;
const LONGEST_NAME: usize = 80;
const BARS: usize = 4;

/// What the extension wants: the days from the first to the last, both included. Without them it is today.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ask {
    is: Kind,
    pub from: Option<String>,
    pub to: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Usage,
}

impl Ask {
    /// Nothing if the message is something else, or if a day in it is none.
    pub fn parse(bytes: &[u8]) -> Option<Ask> {
        let ask: Ask = serde_json::from_slice(bytes).ok()?;
        let fine = [&ask.from, &ask.to].into_iter().flatten().all(|d| date(d).is_some());
        fine.then_some(ask)
    }
}

/// Why there is no text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// The user has not turned on AI access.
    Off,
    Unreadable,
}

/// The answer for the extension.
/// `summary` is what the tool `usage_summary` gives to AI apps, so both can only see the same.
pub fn answer(summary: Result<Value, Refused>) -> String {
    let said = match summary {
        Ok(summary) => json!({ "text": text(&summary), "bars": bars(&summary) }),
        Err(Refused::Off) => json!({ "off": true }),
        Err(Refused::Unreadable) => json!({ "failed": true }),
    };
    json!({ "usage": said }).to_string()
}

/// The websites with the most time and their milliseconds, for a small picture above the text. The apps if the text has
/// no website.
fn bars(summary: &Value) -> Vec<(String, i64)> {
    let part = if summary["all_days"].is_null() { &summary["days"][0] } else { &summary["all_days"] };
    let apps = part["apps"].as_array().map_or(&[][..], Vec::as_slice);
    let mut sites: Vec<(String, i64)> = Vec::new();
    for site in apps.iter().filter_map(|a| a["websites"].as_array()).flatten() {
        let (name, ms) = (name(&site["site"]), ms(&site["minutes"]));
        match sites.iter_mut().find(|(known, _)| *known == name) {
            Some((_, all)) => *all += ms,
            None => sites.push((name, ms)),
        }
    }
    if sites.is_empty() {
        sites = apps.iter().map(|a| (name(&a["app"]), ms(&a["minutes"]))).collect();
    }
    sites.sort_by_key(|(_, ms)| -ms);
    sites.truncate(BARS);
    sites
}

pub fn text(summary: &Value) -> String {
    let days = summary["days"].as_array().map_or(&[][..], Vec::as_slice);
    let mut lines = vec!["My computer use, recorded by CountLet on my PC. \"Time\" is time with an app in front.".to_owned()];
    match days {
        [day] => {
            lines.push(String::new());
            lines.push(format!("{}: {}", day_name(day, summary), totals(day)));
            apps(day, MOST_APPS, &mut lines);
        }
        _ => {
            let all = &summary["all_days"];
            let ends = [days.first(), days.last()].map(|d| d.and_then(|d| d["date"].as_str()).unwrap_or_default());
            lines.push(String::new());
            lines.push(format!("{} to {}: {}", ends[0], ends[1], totals(all)));
            apps(all, MOST_APPS, &mut lines);
            for day in days {
                lines.push(String::new());
                lines.push(format!("{}: {}", day_name(day, summary), totals(day)));
                let few = day["apps"].as_array().into_iter().flatten().take(FEW_APPS);
                let few: Vec<_> = few.map(|a| format!("{} {}", name(&a["app"]), time(a))).collect();
                if !few.is_empty() {
                    lines.push(format!("- {}", few.join(", ")));
                }
            }
        }
    }
    lines.join("\n")
}

fn day_name(day: &Value, summary: &Value) -> String {
    let date = day["date"].as_str().unwrap_or_default();
    let name = format!("{}, {date}", day["weekday"].as_str().unwrap_or_default());
    // "2026-12-24T14:41:07"
    match summary["now"].as_str().and_then(|now| now.split_once('T')) {
        Some((today, clock)) if today == date => format!("{name} (today, until {})", clock.get(..5).unwrap_or(clock)),
        _ => name,
    }
}

fn totals(part: &Value) -> String {
    if part["minutes"].as_f64().unwrap_or(0.0) <= 0.0 {
        return "nothing recorded".into();
    }
    let mut said = format!("{} in {}", time(part), count(part));
    for (key, what) in [("longest_without_break_minutes", "longest time without a break"), ("late_night_minutes", "late at night")] {
        let ms = ms(&part[key]);
        if ms > 0 {
            said += &format!(", {what} {}", length(ms));
        }
    }
    said
}

fn apps(part: &Value, most: usize, lines: &mut Vec<String>) {
    list(part["apps"].as_array(), "app", most, "", lines, &mut |app, lines| {
        list(app["websites"].as_array(), "site", MOST_SITES, "  ", lines, &mut |_, _| {});
        list(app["browser_pages"].as_array(), "page", MOST_SITES, "  ", lines, &mut |_, _| {});
        let private = &app["private_windows"];
        if !private.is_null() {
            lines.push(format!("  - Private windows: {}, {}", time(private), count(private)));
        }
    });
}

/// One line for each, and one for all that would make it too long.
fn list(
    all: Option<&Vec<Value>>,
    kind: &str,
    most: usize,
    space: &str,
    lines: &mut Vec<String>,
    below: &mut dyn FnMut(&Value, &mut Vec<String>),
) {
    let all = all.map_or(&[][..], Vec::as_slice);
    // One line for a single one more would be no shorter.
    let most = if all.len() == most + 1 { most + 1 } else { most };
    for one in all.iter().take(most) {
        lines.push(format!("{space}- {}: {}, {}", name(&one[kind]), time(one), count(one)));
        below(one, lines);
    }
    if all.len() > most {
        let rest = all[most..].iter().map(|a| ms(&a["minutes"])).sum();
        lines.push(format!("{space}- {} more: {}", all.len() - most, length(rest)));
    }
}

fn ms(minutes: &Value) -> i64 {
    (minutes.as_f64().unwrap_or(0.0) * 60_000.0).round() as i64
}

fn time(part: &Value) -> String {
    length(ms(&part["minutes"]))
}

fn count(part: &Value) -> String {
    visits(part["visits"].as_u64().and_then(|n| u32::try_from(n).ok()).unwrap_or(0))
}

/// Names come from other programs, so they get one short line.
fn name(v: &Value) -> String {
    let name: String = v.as_str().unwrap_or_default().chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    match name.char_indices().nth(LONGEST_NAME) {
        Some((end, _)) => format!("{}…", &name[..end]),
        None => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, minutes: f64, visits: u32) -> Value {
        json!({ "app": name, "minutes": minutes, "visits": visits })
    }

    fn day(date: &str, minutes: f64, apps: Vec<Value>) -> Value {
        json!({
            "date": date, "weekday": "Thursday", "minutes": minutes, "visits": 3,
            "longest_without_break_minutes": minutes / 2.0, "late_night_minutes": 0.0, "apps": apps,
        })
    }

    #[test]
    fn only_whole_questions_count() {
        let ask = |text: &str| Ask::parse(text.as_bytes());
        let today = ask(r#"{"is":"usage"}"#).unwrap();
        assert_eq!((today.from, today.to), (None, None));
        let week = ask(r#"{"is":"usage","from":"2026-12-18","to":"2026-12-24"}"#).unwrap();
        assert_eq!((week.from.as_deref(), week.to.as_deref()), (Some("2026-12-18"), Some("2026-12-24")));
        for bad in [
            "", "{}", "[]", r#"{"is":"ask"}"#, r#"{"is":"usage","from":"2026-02-30"}"#, r#"{"is":"usage","to":"x"}"#,
            r#"{"is":"usage","more":1}"#, r#"{"is":"usage","from":7}"#,
        ] {
            assert_eq!(ask(bad), None, "{bad}");
        }
    }

    #[test]
    fn what_the_extension_hears() {
        for (said, want) in [
            (Err(Refused::Off), json!({ "usage": { "off": true } })),
            (Err(Refused::Unreadable), json!({ "usage": { "failed": true } })),
        ] {
            assert_eq!(serde_json::from_str::<Value>(&answer(said)).unwrap(), want);
        }
        let mut browser = app("Browser", 90.0, 1);
        browser["websites"] = (0..6).map(|i| json!({ "site": format!("{i}.org"), "minutes": i, "visits": 1 })).collect();
        let mut second = app("Second", 5.0, 1);
        second["websites"] = json!([{ "site": "1.org", "minutes": 3.5, "visits": 1 }]);
        let with_sites = json!({ "days": [day("2026-12-24", 95.0, vec![browser, second])] });
        let said = |s: &Value| serde_json::from_str::<Value>(&answer(Ok(s.clone()))).unwrap()["usage"].clone();
        assert_eq!(said(&with_sites)["text"], text(&with_sites));
        assert_eq!(said(&with_sites)["bars"], json!([["5.org", 300_000], ["1.org", 270_000], ["4.org", 240_000], ["3.org", 180_000]]));
        let without = json!({ "days": [day("2026-12-24", 2.0, vec![app("A", 2.0, 1)])] });
        assert_eq!(said(&without)["bars"], json!([["A", 120_000]]));
    }

    #[test]
    fn a_day_with_its_apps_and_websites() {
        let mut browser = app("Browser", 90.0, 1);
        browser["websites"] = json!([{ "site": "a.org", "minutes": 60.0, "visits": 2 }]);
        browser["browser_pages"] = json!([{ "page": "New tab", "minutes": 2.0, "visits": 1 }]);
        browser["private_windows"] = json!({ "minutes": 3.0, "visits": 1 });
        let apps = vec![browser, app("Editor", 0.5, 2)];
        let s = json!({ "days": [day("2026-12-24", 90.5, apps)], "now": "2026-12-24T14:41:07" });
        let text = text(&s);
        let lines: Vec<_> = text.lines().skip(2).collect();
        assert_eq!(lines, [
            "Thursday, 2026-12-24 (today, until 14:41): 1 h 30 min in 3 visits, longest time without a break 45 min",
            "- Browser: 1 h 30 min, 1 visit",
            "  - a.org: 1 h 0 min, 2 visits",
            "  - New tab: 2 min, 1 visit",
            "  - Private windows: 3 min, 1 visit",
            "- Editor: 30 s, 2 visits",
        ]);
    }

    #[test]
    fn several_days_are_told_together_and_one_by_one() {
        let days = json!([day("2026-12-23", 0.0, vec![]), day("2026-12-24", 10.0, vec![app("A", 6.0, 1), app("B", 4.0, 1)])]);
        let mut all = day("", 10.0, vec![app("A", 6.0, 1), app("B", 4.0, 1)]);
        all["late_night_minutes"] = 5.0.into();
        let text = text(&json!({ "days": days, "all_days": all, "now": "2026-12-25T00:00:00" }));
        assert!(text.contains("2026-12-23 to 2026-12-24: 10 min in 3 visits, longest time without a break 5 min, late at night 5 min\n- A: 6 min"));
        assert!(text.contains("Thursday, 2026-12-23: nothing recorded\n"));
        assert!(text.ends_with("Thursday, 2026-12-24: 10 min in 3 visits, longest time without a break 5 min\n- A 6 min, B 4 min"), "{text}");
    }

    #[test]
    fn a_long_list_ends_with_the_rest() {
        let many = |n: usize| (0..n).map(|i| app(&format!("App {i}"), 1.0, 1)).collect::<Vec<_>>();
        let lines = |n| text(&json!({ "days": [day("2026-12-24", 9.0, many(n))] })).lines().skip(3).map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(lines(MOST_APPS + 1).len(), MOST_APPS + 1);
        let long = lines(MOST_APPS + 4);
        assert_eq!((long.len(), long.last().unwrap().as_str()), (MOST_APPS + 1, "- 4 more: 4 min"));
    }

    #[test]
    fn strange_names_and_strange_data_do_no_harm() {
        let long = "é".repeat(500);
        let s = text(&json!({ "days": [day("2026-12-24", 2.0, vec![app("a\nb\u{7}", 1.0, 1), app(&long, 1.0, 1)])] }));
        assert!(s.contains("- a b : 1 min") && s.lines().all(|l| l.len() < 300));
        for odd in [json!(null), json!([]), json!({ "days": 7 }), json!({ "days": [7] }), json!({ "days": [] })] {
            assert!(text(&odd).starts_with("My computer use"));
        }
    }
}
