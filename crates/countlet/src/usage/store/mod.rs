//! The usage database: writing, reading, keeping time and deleting.

pub use crate::win::sqlite::Fault;
use crate::win::sqlite::{Db, Value};
use countlet_core::usage::{Detail, Period};
use files::{damaged, file_fault, remove, side_files};
use known::Known;
use std::{fs, path::{Path, PathBuf}};

mod files;
mod forgetting;
mod known;
mod reading;
mod rows;

pub use files::delete_all;
pub use rows::Rows;

const VERSION: i64 = 3;
/// New in version 2.
const BREAKS: &str = "CREATE TABLE break (id INTEGER PRIMARY KEY, kind TEXT NOT NULL, start INTEGER NOT NULL, \
                      stop INTEGER, UNIQUE (kind, start))";
/// New in version 3: the nights that the user corrected. The others are worked out when they are looked at.
const NIGHTS: &str = "CREATE TABLE night (day INTEGER PRIMARY KEY, start INTEGER NOT NULL, stop INTEGER NOT NULL)";
const TABLES: [&str; 9] = [
    BREAKS,
    NIGHTS,
    "CREATE TABLE app (id INTEGER PRIMARY KEY, file TEXT NOT NULL UNIQUE COLLATE NOCASE, name TEXT NOT NULL)",
    "CREATE TABLE run (id INTEGER PRIMARY KEY, app INTEGER NOT NULL REFERENCES app, opened INTEGER NOT NULL, \
     closed INTEGER)",
    "CREATE TABLE focus (id INTEGER PRIMARY KEY, start INTEGER NOT NULL, stop INTEGER NOT NULL, \
     run INTEGER REFERENCES run, ended TEXT NOT NULL)",
    "CREATE TABLE text (id INTEGER PRIMARY KEY, kind TEXT NOT NULL, text TEXT NOT NULL, UNIQUE (kind, text))",
    "CREATE TABLE detail (id INTEGER PRIMARY KEY, start INTEGER NOT NULL, stop INTEGER NOT NULL, \
     focus INTEGER NOT NULL REFERENCES focus, text INTEGER NOT NULL REFERENCES text, page INTEGER)",
    "CREATE INDEX focus_start ON focus(start)",
    "CREATE INDEX detail_start ON detail(start)",
];
/// They change no answer, only how fast it comes. So they need no version of their own.
const INDEXES: [&str; 4] = [
    "CREATE INDEX IF NOT EXISTS detail_focus ON detail(focus)",
    "CREATE INDEX IF NOT EXISTS detail_text ON detail(text)",
    "CREATE INDEX IF NOT EXISTS focus_run ON focus(run)",
    "CREATE INDEX IF NOT EXISTS run_app ON run(app, opened)",
];
const SITE: &str = "site";
const PRIVATE: &str = "private";
const PAGE: &str = "page";

/// One running program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunInfo {
    pub id: u64,
    pub exe: String,
    pub name: String,
    pub opened: i64,
    pub closed: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct KnownApp {
    pub exe: String,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rest {
    Locked,
    Sleep,
}

/// The computer was locked or asleep. No app has time in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Break {
    pub kind: Rest,
    pub start: i64,
    /// Nothing until it is over, or if CountLet ended before that.
    pub stop: Option<i64>,
}

/// What to delete of the optional details.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Details {
    Sites,
    Private,
}

/// What belongs to a detail in the table of texts.
fn kinds(which: &Details) -> [&'static str; 2] {
    match which {
        Details::Sites => [SITE, PAGE],
        Details::Private => [PRIVATE; 2],
    }
}

/// Something that happened beside the periods in front.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    pub at: i64,
    pub kind: MarkKind,
}

/// With the end, if it is known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarkKind {
    Opened(KnownApp),
    Closed(KnownApp),
    Locked(Option<i64>),
    Asleep(Option<i64>),
}

pub struct Store {
    path: PathBuf,
    pub(super) db: Db,
    known: Known,
    /// Deleted text may still be in the files, because another program was reading them.
    unclean: bool,
}

impl Store {
    /// Makes the file if needed. A damaged one is set aside, so that recording can go on.
    pub fn open(path: &Path) -> Result<Store, Fault> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(file_fault)?;
        }
        match Self::open_once(path) {
            Err(f) if f.is_damage() => {
                crate::diag::failed(countlet_core::health::Problem::UsageDamaged, f.code);
                // First, so that the new database can never meet the journal of the old one.
                side_files(path).iter().try_for_each(|f| remove(f))?;
                fs::rename(path, damaged(path)).map_err(file_fault)?;
                Self::open_once(path)
            }
            done => done,
        }
    }

    fn open_once(path: &Path) -> Result<Store, Fault> {
        let db = Db::open(path)?;
        let version = db.number("PRAGMA user_version", &[])?.unwrap_or(0);
        if !(0..=VERSION).contains(&version) {
            return Err(Fault::new(-1, "made by another version of CountLet"));
        }
        if db.rows("PRAGMA quick_check(1)", &[], |r| r.text(0))? != [Some("ok".to_owned())] {
            return Err(Fault::new(11, "damaged"));
        }
        for pragma in ["journal_mode = WAL", "synchronous = FULL", "secure_delete = ON", "foreign_keys = ON"] {
            db.run(&format!("PRAGMA {pragma}"), &[])?;
        }
        if version == 0 {
            whole(&db, || {
                TABLES.iter().try_for_each(|t| db.run(t, &[]))?;
                db.run(&format!("PRAGMA user_version = {VERSION}"), &[])
            })?;
        }
        if (1..VERSION).contains(&version) {
            whole(&db, || {
                if version == 1 {
                    db.run(BREAKS, &[])?;
                }
                db.run(NIGHTS, &[])?;
                db.run(&format!("PRAGMA user_version = {VERSION}"), &[])
            })?;
        }
        whole(&db, || INDEXES.iter().try_for_each(|i| db.run(i, &[])))?;
        Ok(Store { path: path.into(), db, known: Known::default(), unclean: false })
    }

    /// For another process, which must change nothing.
    pub fn only_read(path: &Path) -> Result<Store, Fault> {
        let db = Db::read_only(path)?;
        if db.number("PRAGMA user_version", &[])? != Some(VERSION) {
            return Err(Fault::new(-1, "made by another version of CountLet"));
        }
        Ok(Store { path: path.into(), db, known: Known::default(), unclean: false })
    }

    /// Writes all of it, or nothing. After a fault the same call can simply be made again.
    pub fn write(
        &mut self,
        runs: &[RunInfo],
        periods: &[Period],
        details: &[Detail],
        breaks: &[Break],
    ) -> Result<(), Fault> {
        let mut known = self.known.clone();
        whole(&self.db, || {
            self.write_breaks(breaks)?;
            known.write(&self.db, runs, periods, details)
        })?;
        self.known = known;
        if self.unclean {
            self.clean_files();
        }
        Ok(())
    }

    /// Writing the same ones again changes nothing.
    fn write_breaks(&self, breaks: &[Break]) -> Result<(), Fault> {
        breaks.iter().try_for_each(|b| {
            let kind = match b.kind {
                Rest::Locked => "locked",
                Rest::Sleep => "sleep",
            };
            self.db.run(
                "INSERT INTO break (kind, start, stop) VALUES (?1, ?2, ?3) \
                 ON CONFLICT (kind, start) DO UPDATE SET stop = excluded.stop",
                &[Value::Text(kind), Value::Int(b.start), b.stop.into()],
            )
        })
    }

    /// Several questions about the same moment, whatever is written meanwhile.
    pub(super) fn at_once<T>(&self, ask: impl FnOnce() -> Result<T, Fault>) -> Result<T, Fault> {
        transaction(&self.db, "BEGIN", ask)
    }

    /// Without times, the estimate counts again.
    pub fn correct_night(&mut self, day: i64, times: Option<(i64, i64)>) -> Result<(), Fault> {
        match times {
            Some((start, stop)) => self.db.run(
                "INSERT INTO night (day, start, stop) VALUES (?1, ?2, ?3) \
                 ON CONFLICT (day) DO UPDATE SET start = excluded.start, stop = excluded.stop",
                &[day, start, stop].map(Value::Int),
            ),
            None => self.forget("DELETE FROM night WHERE day = ?1", &[Value::Int(day)]),
        }
    }
}

/// All of the changes, or none of them.
fn whole(db: &Db, change: impl FnOnce() -> Result<(), Fault>) -> Result<(), Fault> {
    transaction(db, "BEGIN IMMEDIATE", change)
}

fn transaction<T>(db: &Db, begin: &str, work: impl FnOnce() -> Result<T, Fault>) -> Result<T, Fault> {
    db.run(begin, &[])?;
    let done = work().and_then(|t| db.run("COMMIT", &[]).map(|()| t));
    if done.is_err() {
        // SQLite may have ended it already; then this has nothing to do.
        let _ = db.run("ROLLBACK", &[]);
    }
    done
}

#[cfg(test)]
mod tests;
