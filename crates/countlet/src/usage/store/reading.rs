//! Everything that is asked of the database. Nothing here changes it.

use super::{kinds, Details, KnownApp, Mark, MarkKind, RunInfo, Rows, Store, PAGE, PRIVATE};
use crate::win::sqlite::{Fault, Value};
use countlet_core::{browser::{host, Shown}, report::{Span, Stay}, usage::{Detail, Period}};
use std::collections::HashMap;

/// No single period is longer, so older ones need not be looked at.
const LONGEST_PERIOD: i64 = 7 * 86_400_000;

impl Store {
    /// The end of the newest period.
    pub fn newest(&self) -> Result<Option<i64>, Fault> {
        self.db.number("SELECT stop FROM focus ORDER BY start DESC LIMIT 1", &[])
    }

    /// The start of the oldest period.
    pub fn oldest(&self) -> Result<Option<i64>, Fault> {
        self.db.number("SELECT start FROM focus ORDER BY start LIMIT 1", &[])
    }

    /// When apps were opened and closed, and when the computer was locked or asleep.
    pub fn marks(&self, from: i64, to: i64) -> Result<Vec<Mark>, Fault> {
        self.at_once(|| self.marks_now(from, to))
    }

    fn marks_now(&self, from: i64, to: i64) -> Result<Vec<Mark>, Fault> {
        let ends = [Value::Int(from), Value::Int(to)];
        let mut all = Vec::new();
        for (time, make) in [("opened", MarkKind::Opened as fn(_) -> _), ("closed", MarkKind::Closed)] {
            let sql = format!(
                "SELECT r.{time}, a.file, a.name FROM run r JOIN app a ON a.id = r.app \
                 WHERE r.{time} >= ?1 AND r.{time} < ?2 ORDER BY r.{time}, r.id"
            );
            all.extend(self.db.rows(&sql, &ends, |r| {
                let app = KnownApp { exe: r.text(1).unwrap_or_default(), name: r.text(2).unwrap_or_default() };
                Mark { at: r.int(0).unwrap_or(0), kind: make(app) }
            })?);
        }
        let sql = "SELECT start, stop, kind FROM break \
                   WHERE start < ?2 AND coalesce(stop, start) >= ?1 ORDER BY start, id";
        all.extend(self.db.rows(sql, &ends, |r| {
            let make = if r.text(2).as_deref() == Some("locked") { MarkKind::Locked } else { MarkKind::Asleep };
            Mark { at: r.int(0).unwrap_or(0), kind: make(r.int(1)) }
        })?);
        Ok(all)
    }

    /// The names of all saved sites, without their parts.
    pub fn sites(&self) -> Result<Vec<String>, Fault> {
        let sql = "SELECT text FROM text WHERE kind = 'site'";
        let mut all = self.db.rows(sql, &[], |r| host(&r.text(0).unwrap_or_default()).to_owned())?;
        all.sort();
        all.dedup();
        Ok(all)
    }

    /// The words of all saved pages of browsers.
    pub fn pages(&self) -> Result<Vec<String>, Fault> {
        self.db.rows("SELECT text FROM text WHERE kind = 'page' ORDER BY text", &[], |r| r.text(0).unwrap_or_default())
    }

    /// Whether time was saved for this part of a site.
    pub fn has_address(&self, address: &str) -> Result<bool, Fault> {
        let name = [Value::Text(address)];
        Ok(self.db.number("SELECT 1 FROM text WHERE kind = 'site' AND text = ?1", &name)?.is_some())
    }

    /// The nights that the user corrected, by their dates such as 20261223.
    pub fn nights(&self) -> Result<HashMap<i64, (i64, i64)>, Fault> {
        let n = |r: &crate::win::sqlite::Row, at| r.int(at).unwrap_or(0);
        let all = self.db.rows("SELECT day, start, stop FROM night", &[], |r| (n(r, 0), (n(r, 1), n(r, 2))))?;
        Ok(all.into_iter().collect())
    }

    /// Whether anything of this kind is saved.
    pub fn has(&self, private: bool) -> Result<bool, Fault> {
        let which = if private { Details::Private } else { Details::Sites };
        Ok(self.db.number("SELECT 1 FROM text WHERE kind IN (?1, ?2) LIMIT 1", &kinds(&which).map(Value::Text))?.is_some())
    }

    pub fn apps(&self) -> Result<Vec<KnownApp>, Fault> {
        self.db.rows("SELECT file, name FROM app ORDER BY name COLLATE NOCASE", &[], |r| KnownApp {
            exe: r.text(0).unwrap_or_default(),
            name: r.text(1).unwrap_or_default(),
        })
    }

    /// Everything between two times. A period that began earlier or ends later comes as a whole.
    pub fn read(&self, from: i64, to: i64) -> Result<Rows, Fault> {
        self.at_once(|| self.read_now(from, to))
    }

    /// The same as if these were written already. Nothing of it reaches the disk, so it can be asked every second.
    pub fn preview(
        &self,
        (runs, periods, details): (&[RunInfo], &[Period], &[Detail]),
        from: i64,
        to: i64,
    ) -> Result<Rows, Fault> {
        self.db.run("BEGIN IMMEDIATE", &[])?;
        let mut known = self.known.clone();
        let rows = known.write(&self.db, runs, periods, details).and_then(|()| self.read_now(from, to));
        // SQLite may have ended it already after a fault.
        let undone = self.db.run("ROLLBACK", &[]);
        rows.and_then(|rows| undone.map(|()| rows))
    }

    fn read_now(&self, from: i64, to: i64) -> Result<Rows, Fault> {
        let mut rows = Rows::default();
        // Rows after `to` can be left from a time when the date was wrong.
        let ends = [from, from.saturating_sub(LONGEST_PERIOD), to];
        let mut apps = HashMap::new();
        let known = self.db.rows("SELECT id, file, name FROM app", &[], |r| {
            let text = |i| r.text(i).unwrap_or_default();
            (r.int(0).unwrap_or(0), KnownApp { exe: text(1), name: text(2) })
        })?;
        for (id, app) in known {
            apps.insert(id, rows.apps.len());
            rows.apps.push(app);
        }
        let mut places = HashMap::new();
        let found = self.db.rows(
            "SELECT f.id, f.start, f.stop, r.app FROM focus f LEFT JOIN run r ON r.id = f.run \
             WHERE f.start > ?2 AND f.start < ?3 AND f.stop > ?1 AND f.stop > f.start ORDER BY f.start, f.id",
            &ends.map(Value::Int),
            |r| (r.int(0).unwrap_or(0), r.int(1).unwrap_or(0), r.int(2).unwrap_or(0), r.int(3)),
        )?;
        for (id, start, stop, app) in found {
            places.insert(id, rows.spans.len());
            rows.spans.push(Span { start, stop, app: app.and_then(|a| apps.get(&a).copied()) });
        }
        let mut sites = HashMap::new();
        let found = self.db.rows(
            "SELECT d.focus, d.start, d.stop, t.id, t.kind, t.text FROM detail d JOIN text t ON t.id = d.text \
             WHERE d.start > ?2 AND d.start < ?3 AND d.stop > ?1 AND d.stop > d.start \
             AND t.kind IN ('site', 'private', 'page') ORDER BY d.start, d.id",
            &ends.map(Value::Int),
            |r| {
                let n = |i| r.int(i).unwrap_or(0);
                let text = r.text(5).unwrap_or_default();
                let site = match r.text(4).as_deref() {
                    Some(PRIVATE) => Shown::Private,
                    Some(PAGE) => Shown::Page(text),
                    _ => Shown::Site(text),
                };
                (n(0), n(1), n(2), n(3), site)
            },
        )?;
        for (focus, start, stop, text, name) in found {
            let Some(&span) = places.get(&focus) else { continue };
            let site = *sites.entry(text).or_insert_with(|| {
                rows.sites.push(name);
                rows.sites.len() - 1
            });
            rows.stays.push(Stay { start, stop, span, site });
        }
        Ok(rows)
    }
}
