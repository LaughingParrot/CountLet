//! The files of the database: a damaged one that was set aside, and deleting every trace.

use super::whole;
use crate::win::sqlite::{Db, Fault};
use std::{fs, io, path::{Path, PathBuf}};

/// Deletes every trace. If another program is reading, it gets an empty database instead of no file.
pub fn delete_all(path: &Path) -> Result<(), Fault> {
    if path.exists() {
        match empty(path) {
            Err(f) if !f.is_damage() => return Err(f),
            _ => {}
        }
    }
    remove(&damaged(path))?;
    // The journal goes first: left alone, it could bring deleted rows back into a new database.
    match side_files(path).iter().try_for_each(|f| remove(f)).and_then(|()| remove(path)) {
        // In use, but empty by now.
        Err(_) if empty(path).is_ok() => Ok(()),
        done => done,
    }
}

fn empty(path: &Path) -> Result<(), Fault> {
    let db = Db::open(path)?;
    db.run("PRAGMA secure_delete = ON", &[])?;
    let tables =
        db.rows("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'", &[], |r| {
            r.text(0).unwrap_or_default().replace('"', "\"\"")
        })?;
    whole(&db, || tables.iter().try_for_each(|t| db.run(&format!("DELETE FROM \"{t}\""), &[])))?;
    db.run("VACUUM", &[])?;
    db.run("PRAGMA wal_checkpoint(TRUNCATE)", &[])
}

pub(super) fn damaged(path: &Path) -> PathBuf {
    path.with_file_name("usage.damaged.db")
}

/// SQLite's own files beside the database.
pub(super) fn side_files(path: &Path) -> [PathBuf; 2] {
    ["db-wal", "db-shm"].map(|end| path.with_extension(end))
}

pub(super) fn remove(path: &Path) -> Result<(), Fault> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(file_fault(e)),
        _ => Ok(()),
    }
}

pub(super) fn file_fault(e: io::Error) -> Fault {
    Fault::new(-1, e.to_string())
}
