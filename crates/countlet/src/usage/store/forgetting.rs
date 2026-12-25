//! Deleting, down to the traces in the files.

use super::{files::{damaged, remove}, kinds, whole, Details, Store};
use crate::win::sqlite::{Fault, Value};
use countlet_core::{browser::host, rules::Kind};
use std::fs;

impl Store {
    pub fn forget_older(&mut self, before: i64) -> Result<(), Fault> {
        let copy = damaged(&self.path);
        let changed = fs::metadata(&copy).and_then(|m| m.modified()).ok();
        let age = changed.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
        if age.is_some_and(|t| (t.as_millis() as i64) < before) {
            remove(&copy)?;
        }
        let old = [
            "DELETE FROM night WHERE stop < ?1",
            "DELETE FROM break WHERE coalesce(stop, start) < ?1",
            "DELETE FROM focus WHERE stop < ?1",
        ];
        self.forget_all(&old, &[Value::Int(before)])
    }

    /// Deletes all apps or websites whose name in lower case is meant.
    /// Nothing can be deleted from inside a damaged copy, so it goes as a whole.
    pub fn forget_named(&mut self, kind: Kind, is_meant: impl Fn(&str) -> bool) -> Result<(), Fault> {
        remove(&damaged(&self.path))?;
        let (names, delete) = match kind {
            Kind::Apps => ("SELECT id, file FROM app", "DELETE FROM focus WHERE run IN (SELECT id FROM run WHERE app IN"),
            Kind::Sites => ("SELECT id, text FROM text WHERE kind = 'site'", "DELETE FROM detail WHERE (text IN"),
        };
        let all = self.db.rows(names, &[], |r| (r.int(0).unwrap_or(0), r.text(1).unwrap_or_default()))?;
        let found = all.iter().filter(|(_, name)| is_meant(&name.to_lowercase())).map(|(id, _)| id.to_string());
        self.forget(&format!("{delete} ({}))", found.collect::<Vec<_>>().join(",")), &[])
    }

    pub fn forget_details(&mut self, which: &Details) -> Result<(), Fault> {
        remove(&damaged(&self.path))?;
        let kinds = kinds(which).map(Value::Text);
        self.forget("DELETE FROM detail WHERE text IN (SELECT id FROM text WHERE kind IN (?1, ?2))", &kinds)
    }

    /// Forgets the part. Its time stays with the site.
    pub fn forget_address(&mut self, address: &str) -> Result<(), Fault> {
        remove(&damaged(&self.path))?;
        let names = [Value::Text(host(address)), Value::Text(address)];
        self.db.run("INSERT INTO text (kind, text) VALUES ('site', ?1) ON CONFLICT DO NOTHING", &names[..1])?;
        self.forget(
            "UPDATE detail SET text = (SELECT id FROM text WHERE kind = 'site' AND text = ?1) \
             WHERE text = (SELECT id FROM text WHERE kind = 'site' AND text = ?2)",
            &names,
        )
    }

    pub fn forget_nights(&mut self) -> Result<(), Fault> {
        remove(&damaged(&self.path))?;
        self.forget("DELETE FROM night", &[])
    }

    pub(in crate::usage) fn forget(&mut self, sql: &str, values: &[Value]) -> Result<(), Fault> {
        self.forget_all(&[sql], values)
    }

    /// Deletes, then everything that nothing points to any more, then the traces in the files.
    fn forget_all(&mut self, sql: &[&str], values: &[Value]) -> Result<(), Fault> {
        let mut known = self.known.clone();
        whole(&self.db, || {
            // What points to a deleted row goes next. The end of the transaction fails if anything is left.
            self.db.run("PRAGMA defer_foreign_keys = ON", &[])?;
            sql.iter().try_for_each(|sql| self.db.run(sql, values))?;
            for unused in [
                "DELETE FROM detail WHERE focus NOT IN (SELECT id FROM focus)",
                "DELETE FROM text WHERE id NOT IN (SELECT text FROM detail)",
                "DELETE FROM run WHERE id NOT IN (SELECT run FROM focus WHERE run IS NOT NULL)",
                "DELETE FROM app WHERE id NOT IN (SELECT app FROM run)",
            ] {
                self.db.run(unused, &[])?;
            }
            known.check(&self.db)
        })?;
        self.known = known;
        self.clean_files();
        Ok(())
    }

    pub(super) fn clean_files(&mut self) {
        // The first number is 1 while another program reads.
        self.unclean = self.db.number("PRAGMA wal_checkpoint(TRUNCATE)", &[]) != Ok(Some(0));
    }
}
