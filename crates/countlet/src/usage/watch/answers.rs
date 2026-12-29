//! Answers to the questions of the interface, with the thread or while tracking is off.

use super::{events::{last_input, now}, saving::forget_older, Thread};
use crate::{
    diag,
    usage::{
        figures::{time_of, Figures, Reach},
        nights::last_nights,
        raw::{Part, Table},
        store::{delete_all, Details, Fault, KnownApp, Rows, Store},
        AppRow, Ask, Look, Report,
    },
    win::{browsers, link, program::each_window},
};
use countlet_core::{browser::{host, is_known, title}, extension::{Day, Times}, health::Problem, report, rules::Kind, settings::UsageSettings, usage::Ended};
use std::{collections::BTreeMap, path::Path};
use crate::win::com::Com;

const NO_GLANCE: Report = Report::Glance { today: None, rest: None, focus: None };

impl<T: Fn(Report)> Thread<T> {
    fn glance(&mut self) -> Report {
        self.attend();
        let settings = self.watcher.settings().clone();
        let today = self.recent(Reach::Today).map(|mut rows| {
            rows.hide(&settings);
            let days = Reach::Today.days();
            report::clip(&mut rows.spans, &mut rows.stays, days[0], days[1]);
            rows.spans.iter().filter(|s| s.app.is_some()).map(|s| s.stop - s.start).sum()
        });
        let up = now().at.up;
        let rest = if self.health.is_active() { self.care.next_break(up) } else { None };
        Report::Glance { today, rest, focus: self.focus.as_mut().map(|(f, _)| f.going(up).left) }
    }

    fn times_of(&mut self, look: &Look) -> Times {
        self.attend();
        let settings = self.watcher.settings().clone();
        let (ms, visits) = self.recent(Reach::Today).map_or((0, 0), |mut rows| {
            rows.hide(&settings);
            let days = Reach::Today.days();
            report::clip(&mut rows.spans, &mut rows.stays, days[0], days[1]);
            time_of(&rows, &look.name)
        });
        let up = now().at.up;
        Times { ms, visits, limit: look.limit.as_ref().filter(|_| self.health.on).map(|l| self.care.bound(l, up)) }
    }

    pub(super) fn answer(&mut self, a: Ask) {
        if let Ask::Spent(limits) = &a {
            self.attend();
            let up = now().at.up;
            return (self.tell)(Report::Spent(limits.iter().map(|l| self.care.spent(l, up)).collect()));
        }
        if a == Ask::Glance {
            let glance = self.glance();
            return (self.tell)(glance);
        }
        if a == Ask::Access {
            return self.browsers.relays().into_iter().for_each(link::check);
        }
        if let Ask::Shown(look) = a {
            // What the browser said before the question may still wait behind it.
            self.hear_browsers();
            let is_there = self.browsers.said(look.relay).is_some_and(|s| s.key() == look.name);
            let times = is_there.then(|| self.times_of(&look));
            return (self.tell)(Report::Shown(look, times));
        }
        if let Ask::Day(relay, id) = a {
            let settings = self.watcher.settings().clone();
            let day = self.recent(Reach::Today).map(|rows| day_of(rows, &settings)).unwrap_or_default();
            return (self.tell)(Report::Day(relay, id, day));
        }
        if a == Ask::Focus {
            self.attend();
            return self.tell_focus();
        }
        if let Ask::Figures(reach, settings) = &a {
            // Asked every second while the page is open, so nothing is written for it.
            if let Some(rows) = self.recent(*reach) {
                (self.tell)(figures(*reach, rows, settings));
            }
            return;
        }
        let deletes = a.deletes();
        if deletes {
            self.watcher.finish(Ended::Switched, now().at);
        }
        let done = if a == Ask::DeleteAll {
            self.watcher.forget_unwritten(now().at);
            self.store = None;
            delete_all(&self.path).map(|()| Report::Deleted(true))
        } else {
            self.try_save(if deletes { i64::MAX } else { last_input() }).and_then(|()| match &mut self.store {
                Some(store) => answer(store, a),
                None => Err(Fault::new(-1, "no database")),
            })
        };
        match done {
            Ok(r) => {
                self.report(Ok(()));
                (self.tell)(r);
            }
            Err(f) if deletes => {
                diag::failed(Problem::UsageDelete, f.code);
                (self.tell)(Report::Deleted(false));
            }
            Err(f) => {
                self.report(Err(f));
            }
        }
        if deletes {
            self.stale = true;
            self.look();
        }
    }
}

fn answer(store: &mut Store, a: Ask) -> Result<Report, Fault> {
    match a {
        Ask::Figures(reach, settings) => {
            let days = reach.days();
            return Ok(figures(reach, store.read(days[0], days[days.len() - 1])?, &settings));
        }
        Ask::Apps => return Ok(Report::Apps(app_rows(store.apps()?))),
        Ask::Sites => return Ok(Report::Sites(store.sites()?)),
        Ask::Pages => return Ok(Report::Pages(store.pages()?)),
        // Without a running thread no browser is connected.
        Ask::Access => return Ok(Report::Browsers(Vec::new())),
        Ask::Has(d) => {
            let has = store.has(d == Details::Private)?;
            return Ok(Report::Has(d, has));
        }
        Ask::Spent(limits) => return Ok(Report::Spent(vec![0; limits.len()])),
        // The same: nobody knows what they show.
        Ask::Shown(look) => return Ok(Report::Shown(look, None)),
        Ask::Day(relay, id) => return Ok(Report::Day(relay, id, Day::default())),
        Ask::Glance => return Ok(NO_GLANCE),
        Ask::Focus => return Ok(Report::Focus(None)),
        Ask::Nights(plan) => return Ok(Report::Nights(last_nights(store, &plan)?)),
        Ask::CorrectNight(day, times, plan) => {
            store.correct_night(day, times)?;
            return Ok(Report::Nights(last_nights(store, &plan)?));
        }
        Ask::HasNights => return Ok(Report::HasNights(!store.nights()?.is_empty())),
        Ask::ForgetNights => store.forget_nights()?,
        Ask::HasAddress(a) => {
            let has = store.has_address(&a)?;
            return Ok(Report::HasAddress(a, has));
        }
        Ask::Rows(table, first, size) => return Ok(Report::Rows(table, store.part(table, first, size)?)),
        Ask::Write(table, path) => return Ok(Report::Written(write(store, table, &path).is_ok())),
        // A part of a website goes with it.
        Ask::ForgetNames(Kind::Sites, names) => store.forget_named(Kind::Sites, |n| names.contains(host(n)))?,
        Ask::ForgetNames(kind, names) => store.forget_named(kind, |n| names.contains(n))?,
        Ask::ForgetAddress(a) => store.forget_address(&a)?,
        Ask::DeleteRow(table, id) => store.delete_row(table, id)?,
        Ask::ForgetDetails(d) => store.forget_details(&d)?,
        Ask::ForgetOlder(keep) => forget_older(store, keep)?,
        Ask::DeleteAll => {}
    }
    Ok(Report::Deleted(true))
}

/// A half written file would look like all of it.
fn write(store: &Store, table: Table, path: &Path) -> std::io::Result<()> {
    let new = path.with_extension("csv.new");
    let mut file = std::io::BufWriter::new(std::fs::File::create(&new)?);
    let done = store.write_csv(table, &mut file).and_then(|()| file.into_inner()?.sync_all());
    let done = done.and_then(|()| std::fs::rename(&new, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    done
}

/// The websites of today, those with the most time.
fn day_of(mut rows: Rows, settings: &UsageSettings) -> Day {
    rows.hide(settings);
    let all = Figures::new(Reach::Today, &Reach::Today.days(), rows, &settings.pages).sites;
    Day { ms: all.iter().map(|s| s.ms).sum(), sites: all.into_iter().take(Day::SITES).map(|s| (s.name, s.ms)).collect() }
}

fn figures(reach: Reach, mut rows: Rows, settings: &UsageSettings) -> Report {
    rows.hide(settings);
    Report::Figures(Box::new(Figures::new(reach, &reach.days(), rows, &settings.pages)))
}

/// While tracking is off. Makes no file.
pub fn answer_alone(path: &Path, a: Ask) -> Report {
    let _com = Com::shared();
    let deletes = a.deletes();
    let nothing = |a: &Ask| match a {
        Ask::Figures(reach, settings) => figures(*reach, Rows::default(), settings),
        Ask::Apps => Report::Apps(app_rows(Vec::new())),
        Ask::Sites => Report::Sites(Vec::new()),
        Ask::Pages => Report::Pages(Vec::new()),
        Ask::Access => Report::Browsers(Vec::new()),
        Ask::Has(d) => Report::Has(d.clone(), false),
        Ask::Spent(limits) => Report::Spent(vec![0; limits.len()]),
        Ask::Shown(look) => Report::Shown(look.clone(), None),
        Ask::Day(relay, id) => Report::Day(*relay, *id, Day::default()),
        Ask::Glance => NO_GLANCE,
        Ask::Focus => Report::Focus(None),
        Ask::Nights(_) | Ask::CorrectNight(..) => Report::Nights(Vec::new()),
        Ask::HasNights => Report::HasNights(false),
        Ask::HasAddress(a) => Report::HasAddress(a.clone(), false),
        Ask::Rows(table, ..) => Report::Rows(*table, Part::default()),
        Ask::Write(..) => Report::Written(false),
        _ => Report::Deleted(true),
    };
    if a == Ask::DeleteAll {
        Report::Deleted(delete_all(path).is_ok())
    } else if !path.exists() {
        nothing(&a)
    } else {
        // The report asks every second. The whole file is checked only if it can't simply be read.
        let store = match a {
            Ask::Figures(..) => Store::only_read(path).or_else(|_| Store::open(path)),
            _ => Store::open(path),
        };
        store.and_then(|mut s| answer(&mut s, a.clone())).unwrap_or_else(|_| {
            if deletes {
                Report::Deleted(false)
            } else {
                nothing(&a)
            }
        })
    }
}

/// The apps in the database, those that are open now, and all browsers, so that a rule for one can be made at any time.
fn app_rows(known: Vec<KnownApp>) -> Vec<AppRow> {
    let mut found: BTreeMap<String, AppRow> =
        known.into_iter().map(|app| (app.exe.to_lowercase(), AppRow { app, recorded: true })).collect();
    each_window(|_| false, |_, p| {
        found
            .entry(p.exe.to_lowercase())
            .or_insert_with(|| AppRow { app: KnownApp { exe: p.exe.clone(), name: p.name() }, recorded: false });
    });
    for exe in browsers::installed().into_iter().filter(|e| is_known(e)) {
        found.entry(exe.to_lowercase()).or_insert_with(|| AppRow { app: KnownApp { name: title(&exe), exe }, recorded: false });
    }
    let mut rows: Vec<_> = found.into_values().filter(|r| !is_part_of_windows(&r.app.exe)).collect();
    rows.sort_by_key(|r| r.app.name.to_lowercase());
    rows
}

/// Windows that Windows itself opens for a question. They are no apps that anybody would choose.
fn is_part_of_windows(exe: &str) -> bool {
    const PARTS: [&str; 6] =
        ["openwith.exe", "pickerhost.exe", "consent.exe", "credentialuibroker.exe", "lockapp.exe", "applicationframehost.exe"];
    PARTS.iter().any(|p| p.eq_ignore_ascii_case(exe))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn questions_of_windows_are_no_apps() {
        let app = |exe: &str| KnownApp { exe: exe.into(), name: exe.into() };
        let rows = app_rows(vec![app("OpenWith.exe"), app("a-test-app.exe")]);
        assert!(rows.iter().any(|r| r.app.exe == "a-test-app.exe"));
        assert!(rows.iter().all(|r| r.app.exe != "OpenWith.exe"));
    }

    /// The report asks every second while tracking is paused. Opening the database for writing would check all of it.
    #[test]
    fn the_report_only_reads_while_tracking_is_off() {
        use crate::{usage::store::RunInfo, win::clock};
        use countlet_core::usage::Period;
        let dir = crate::scratch::folder("only-reads");
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("usage.db");
        let mut store = Store::open(&path).unwrap();
        let start = clock::day_start();
        let run = RunInfo { id: 1, exe: "a.exe".into(), name: "A".into(), opened: 0, closed: None };
        let used = Period { key: 1, start, stop: start + 1000, run: Some(1), ended: Ended::Switched };
        store.write(&[run], &[used], &[], &[]).unwrap();
        // Nobody else can write now, but everybody can read.
        store.db.run("BEGIN IMMEDIATE", &[]).unwrap();
        let answer = answer_alone(&path, Ask::Figures(Reach::Today, Box::default()));
        assert!(matches!(&answer, Report::Figures(f) if f.ms == 1000), "{answer:?}");
        drop(store);
        std::fs::remove_dir_all(dir).ok();
    }
}
