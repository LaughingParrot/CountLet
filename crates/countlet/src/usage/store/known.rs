//! Which rows belong to what is in memory, and how they are written.

use super::{RunInfo, PAGE, PRIVATE, SITE};
use crate::win::sqlite::{Db, Fault, Value};
use countlet_core::{browser::Shown, usage::{Detail, Ended, Period}};
use std::collections::HashMap;

/// Which rows belong to what is in memory. Its numbers start again each time CountLet runs.
#[derive(Default, Clone)]
pub(super) struct Known {
    pub(super) runs: HashMap<u64, (RunInfo, Option<i64>)>,
    pub(super) periods: HashMap<u64, i64>,
    /// Period and row of each detail.
    pub(super) details: HashMap<u64, (u64, i64)>,
}

impl Known {
    pub(super) fn write(&mut self, db: &Db, runs: &[RunInfo], periods: &[Period], details: &[Detail]) -> Result<(), Fault> {
        for r in runs {
            let row = self.runs.get(&r.id).and_then(|(_, row)| *row);
            if let Some(row) = row {
                db.run("UPDATE run SET closed = ?1 WHERE id = ?2", &[r.closed.into(), Value::Int(row)])?;
            }
            self.runs.insert(r.id, (r.clone(), row));
        }
        // What is finished stays known until the end, because its details come after it.
        let mut finished = Vec::new();
        let mut emptied = false;
        for p in periods {
            let run = match p.run {
                Some(id) => self.run_row(db, id)?,
                None => None,
            };
            let span = [Value::Int(p.stop), Value::Text(p.ended.code())];
            let row = self.periods.get(&p.key).copied();
            let done = p.ended != Ended::Unfinished;
            let row = match row {
                Some(row) if done && p.stop <= p.start => {
                    db.run("DELETE FROM detail WHERE focus = ?1", &[Value::Int(row)])?;
                    db.run("DELETE FROM focus WHERE id = ?1", &[Value::Int(row)])?;
                    emptied = true;
                    None
                }
                Some(row) => {
                    let [stop, ended] = span;
                    db.run("UPDATE focus SET stop = ?1, ended = ?2 WHERE id = ?3", &[stop, ended, Value::Int(row)])?;
                    Some(row)
                }
                None => {
                    let [stop, ended] = span;
                    let values = [Value::Int(p.start), stop, run.into(), ended];
                    Some(db.insert("INSERT INTO focus (start, stop, run, ended) VALUES (?1, ?2, ?3, ?4)", &values)?)
                }
            };
            match row {
                Some(row) => self.periods.insert(p.key, row),
                None => self.periods.remove(&p.key),
            };
            if done {
                finished.push(p.key);
            }
        }
        for d in details {
            // The period can be missing after a long time without a working database.
            let Some(&focus) = self.periods.get(&d.period) else { continue };
            if let Some(&(_, row)) = self.details.get(&d.key) {
                if d.stop <= d.start {
                    db.run("DELETE FROM detail WHERE id = ?1", &[Value::Int(row)])?;
                    emptied = true;
                } else {
                    db.run("UPDATE detail SET stop = ?1 WHERE id = ?2", &[Value::Int(d.stop), Value::Int(row)])?;
                }
                continue;
            }
            let name = match &d.shown {
                Shown::Site(name) => [Value::Text(SITE), Value::Text(name)],
                Shown::Page(word) => [Value::Text(PAGE), Value::Text(word)],
                Shown::Private => [Value::Text(PRIVATE), Value::Text("")],
            };
            db.run("INSERT INTO text (kind, text) VALUES (?1, ?2) ON CONFLICT DO NOTHING", &name)?;
            let text = db.number("SELECT id FROM text WHERE kind = ?1 AND text = ?2", &name)?;
            let values = [d.start.into(), d.stop.into(), Some(focus), text].map(Value::from);
            let row = db.insert(
                "INSERT INTO detail (start, stop, focus, text) VALUES (?1, ?2, ?3, ?4)",
                &values,
            )?;
            self.details.insert(d.key, (d.period, row));
        }
        if emptied {
            db.run("DELETE FROM text WHERE id NOT IN (SELECT text FROM detail)", &[])?;
        }
        self.periods.retain(|key, _| !finished.contains(key));
        self.details.retain(|_, (period, _)| !finished.contains(period));
        self.runs.retain(|_, (r, row)| r.closed.is_none() || row.is_none());
        Ok(())
    }

    /// The row of a program, made when it is first needed.
    fn run_row(&mut self, db: &Db, id: u64) -> Result<Option<i64>, Fault> {
        let Some((r, row)) = self.runs.get_mut(&id) else { return Ok(None) };
        if row.is_none() {
            let app = [Value::Text(&r.exe), Value::Text(&r.name)];
            db.run(
                "INSERT INTO app (file, name) VALUES (?1, ?2) ON CONFLICT (file) DO UPDATE SET name = excluded.name",
                &app,
            )?;
            let app = db.number("SELECT id FROM app WHERE file = ?1", &app[..1])?;
            // CountLet may have been closed and opened again while the program kept running.
            let known = [app.into(), Value::Int(r.opened)];
            *row = match db.number("SELECT id FROM run WHERE app = ?1 AND opened = ?2", &known)? {
                None => Some(db.insert(
                    "INSERT INTO run (app, opened, closed) VALUES (?1, ?2, ?3)",
                    &[app.into(), Value::Int(r.opened), r.closed.into()],
                )?),
                Some(old) => {
                    db.run("UPDATE run SET closed = ?1 WHERE id = ?2", &[r.closed.into(), Value::Int(old)])?;
                    Some(old)
                }
            };
        }
        Ok(*row)
    }

    /// Forgets rows that were just deleted. A program that still runs gets a new one when needed.
    pub(super) fn check(&mut self, db: &Db) -> Result<(), Fault> {
        let gone = |table: &str, row: i64| {
            db.number(&format!("SELECT 1 FROM {table} WHERE id = ?1"), &[Value::Int(row)]).map(|r| r.is_none())
        };
        for (_, row) in self.runs.values_mut() {
            if let Some(r) = *row {
                if gone("run", r)? {
                    *row = None;
                }
            }
        }
        for (key, row) in self.periods.clone() {
            if gone("focus", row)? {
                self.periods.remove(&key);
            }
        }
        for (key, (_, row)) in self.details.clone() {
            if gone("detail", row)? {
                self.details.remove(&key);
            }
        }
        Ok(())
    }
}
