//! The usage database: writing, reading, keeping time and deleting.

pub use crate::win::sqlite::Fault;
use crate::win::sqlite::{Db, Value};
use countlet_core::{
    browser::{host, Shown},
    settings::UsageSettings,
    report::{Span, Stay},
    rules::Kind,
    usage::{Detail, Ended, Period},
};
use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
};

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
/// No single period is longer, so older ones need not be looked at.
const LONGEST_PERIOD: i64 = 7 * 86_400_000;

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

/// The rows of some time, in the order in which they happened.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Rows {
    pub apps: Vec<KnownApp>,
    pub sites: Vec<Shown>,
    pub spans: Vec<Span>,
    pub stays: Vec<Stay>,
}

/// Which rows belong to what is in memory. Its numbers start again each time CountLet runs.
#[derive(Default, Clone)]
struct Known {
    runs: HashMap<u64, (RunInfo, Option<i64>)>,
    periods: HashMap<u64, i64>,
    /// Period and row of each detail.
    details: HashMap<u64, (u64, i64)>,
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

    /// The nights that the user corrected, by their dates such as 20261223.
    pub fn nights(&self) -> Result<HashMap<i64, (i64, i64)>, Fault> {
        let n = |r: &crate::win::sqlite::Row, at| r.int(at).unwrap_or(0);
        let all = self.db.rows("SELECT day, start, stop FROM night", &[], |r| (n(r, 0), (n(r, 1), n(r, 2))))?;
        Ok(all.into_iter().collect())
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

    pub fn forget_nights(&mut self) -> Result<(), Fault> {
        remove(&damaged(&self.path))?;
        self.forget("DELETE FROM night", &[])
    }

    /// Whether anything of this kind is saved.
    pub fn has(&self, private: bool) -> Result<bool, Fault> {
        let which = if private { Details::Private } else { Details::Sites };
        Ok(self.db.number("SELECT 1 FROM text WHERE kind IN (?1, ?2) LIMIT 1", &kinds(&which).map(Value::Text))?.is_some())
    }

    pub(super) fn forget(&mut self, sql: &str, values: &[Value]) -> Result<(), Fault> {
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

    fn clean_files(&mut self) {
        // The first number is 1 while another program reads.
        self.unclean = self.db.number("PRAGMA wal_checkpoint(TRUNCATE)", &[]) != Ok(Some(0));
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

impl Rows {
    /// Only what touches the time between the two.
    pub fn within(&self, from: i64, to: i64) -> Rows {
        let mut places = HashMap::new();
        let mut rows = Rows { apps: self.apps.clone(), sites: self.sites.clone(), ..Default::default() };
        for (i, s) in self.spans.iter().enumerate().filter(|(_, s)| s.start < to && s.stop > from) {
            places.insert(i, rows.spans.len());
            rows.spans.push(s.clone());
        }
        let stays = self.stays.iter().filter_map(|s| Some(Stay { span: *places.get(&s.span)?, ..s.clone() }));
        rows.stays = stays.collect();
        rows
    }

    /// Leaves out what the user has excepted, as if it had never been recorded.
    pub fn hide(&mut self, settings: &UsageSettings) {
        let hidden: Vec<bool> = self.apps.iter().map(|a| settings.is_excepted(&a.exe)).collect();
        for s in &mut self.spans {
            s.app = s.app.filter(|a| !hidden[*a]);
        }
        let spans = &self.spans;
        let hidden = |s: &Shown| matches!(s, Shown::Site(name) if settings.is_excepted_site(name));
        let hidden: Vec<bool> = self.sites.iter().map(hidden).collect();
        self.stays.retain(|s| spans[s.span].app.is_some() && !hidden[s.site]);
    }
}

impl Known {
    fn write(&mut self, db: &Db, runs: &[RunInfo], periods: &[Period], details: &[Detail]) -> Result<(), Fault> {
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
    fn check(&mut self, db: &Db) -> Result<(), Fault> {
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

fn damaged(path: &Path) -> PathBuf {
    path.with_file_name("usage.damaged.db")
}

/// SQLite's own files beside the database.
fn side_files(path: &Path) -> [PathBuf; 2] {
    ["db-wal", "db-shm"].map(|end| path.with_extension(end))
}

fn remove(path: &Path) -> Result<(), Fault> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(file_fault(e)),
        _ => Ok(()),
    }
}

fn file_fault(e: io::Error) -> Fault {
    Fault::new(-1, e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use countlet_core::rules::Rules;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("countlet-store-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir.join("usage.db")
    }

    fn run(id: u64, exe: &str) -> RunInfo {
        RunInfo { id, exe: exe.into(), name: exe.trim_end_matches(".exe").into(), opened: id as i64, closed: None }
    }

    fn period(key: u64, start: i64, stop: i64, run: Option<u64>, ended: Ended) -> Period {
        Period { key, start, stop, run, ended }
    }

    fn detail(key: u64, period: u64, start: i64, stop: i64, text: &str) -> Detail {
        Detail { key, period, start, stop, shown: Shown::Site(text.into()) }
    }

    /// Seconds and visits of a day that begins at `start`.
    fn day(s: &Store, start: i64) -> (i64, u32) {
        let to = start + 24 * 3_600_000;
        let mut rows = s.read(start, to).unwrap();
        countlet_core::report::clip(&mut rows.spans, &mut rows.stays, start, to);
        let all = countlet_core::report::app_totals(&rows.spans);
        (all.iter().map(|t| t.ms).sum::<i64>() / 1000, all.iter().map(|t| t.visits).sum())
    }

    fn count(s: &Store, table: &str) -> i64 {
        s.db.number(&format!("SELECT count(*) FROM {table}"), &[]).unwrap().unwrap()
    }

    fn apps(s: &Store) -> Vec<String> {
        s.apps().unwrap().into_iter().map(|a| a.exe).collect()
    }

    /// Two apps, three periods and a file in each of the first two.
    fn filled(path: &Path) -> Store {
        let mut s = Store::open(path).unwrap();
        s.write(
            &[run(1, "a.exe"), run(2, "b.exe")],
            &[
                period(1, 1000, 5000, Some(1), Ended::Switched),
                period(2, 5000, 7000, Some(2), Ended::Switched),
                period(3, 7000, 8000, Some(1), Ended::Quit),
            ],
            &[detail(4, 1, 1000, 2000, "secret-name.pdf"), detail(5, 2, 5000, 6000, "other.txt")], &[])
        .unwrap();
        s
    }

    #[test]
    fn writes_and_reads_a_timeline() {
        let mut s = filled(&folder("timeline"));
        assert_eq!(day(&s, 0), (7, 3));
        // Only the part after the start of the day.
        assert_eq!(day(&s, 4000), (4, 3));
        assert_eq!(day(&s, 8000), (0, 0));
        assert_eq!(day(&s, -100_000_000), (0, 0), "all of it is on a later day");
        assert_eq!(s.newest().unwrap(), Some(8000));
        // Back from a break to the same app is not a new visit. An excepted app in between is.
        s.write(&[], &[period(6, 9000, 10_000, Some(1), Ended::Switched)], &[], &[]).unwrap();
        assert_eq!(day(&s, 0), (8, 3));
        s.write(
            &[],
            &[
                period(7, 10_000, 20_000, None, Ended::Switched),
                period(8, 20_000, 21_000, Some(1), Ended::Switched),
            ],
            &[], &[])
        .unwrap();
        assert_eq!(day(&s, 0), (9, 4));
    }

    #[test]
    fn changes_are_whole_and_linked_and_on_the_disk() {
        let path = folder("acid").join("usage.db");
        let s = filled(&path);
        let of = |p: &str| s.db.number(&format!("PRAGMA {p}"), &[]).unwrap();
        assert_eq!((of("synchronous"), of("foreign_keys")), (Some(2), Some(1)));
        let before = count(&s, "focus");
        let half = whole(&s.db, || {
            s.db.run("DELETE FROM detail", &[])?;
            s.db.run("INSERT INTO focus (start, stop, run, ended) VALUES (1, 2, 999, 'quit')", &[])
        });
        assert!(half.is_err(), "no such run");
        assert_eq!((count(&s, "focus"), count(&s, "detail")), (before, 2), "nothing of it stays");
        // Another process sees whole changes only.
        let other = Store::only_read(&path).unwrap();
        s.db.run("BEGIN IMMEDIATE", &[]).unwrap();
        s.db.run("DELETE FROM detail", &[]).unwrap();
        assert_eq!(count(&other, "detail"), 2);
        s.db.run("ROLLBACK", &[]).unwrap();
    }

    #[test]
    fn a_replaced_period_is_one_row() {
        let mut s = Store::open(&folder("replaced")).unwrap();
        s.write(&[run(1, "a.exe")], &[period(1, 0, 10, Some(1), Ended::Unfinished)], &[detail(2, 1, 0, 10, "x")], &[])
            .unwrap();
        s.write(&[], &[period(1, 0, 25, Some(1), Ended::Switched)], &[detail(2, 1, 0, 20, "x")], &[]).unwrap();
        assert_eq!((count(&s, "focus"), count(&s, "detail")), (1, 1));
        assert_eq!(s.db.number("SELECT stop FROM focus WHERE ended = 'switched'", &[]).unwrap(), Some(25));
        assert_eq!(s.db.number("SELECT stop FROM detail", &[]).unwrap(), Some(20));
        assert!(s.known.periods.is_empty() && s.known.details.is_empty(), "finished rows are forgotten");
    }

    #[test]
    fn a_restart_keeps_the_same_run() {
        let path = folder("restart");
        for _ in 0..2 {
            let mut s = Store::open(&path).unwrap();
            s.write(&[run(1, "A.exe")], &[period(1, 0, 10, Some(1), Ended::Quit)], &[], &[]).unwrap();
        }
        let mut s = Store::open(&path).unwrap();
        assert_eq!((count(&s, "app"), count(&s, "run"), count(&s, "focus")), (1, 1, 2));
        s.write(&[RunInfo { closed: Some(99), ..run(7, "a.exe") }], &[], &[], &[]).unwrap();
        assert_eq!(s.db.number("SELECT closed FROM run", &[]).unwrap(), None, "a run without a period is not written");
        s.write(&[], &[period(9, 20, 30, Some(7), Ended::Quit)], &[], &[]).unwrap();
        assert_eq!(count(&s, "run"), 2);
    }

    #[test]
    fn closing_is_written_later() {
        let mut s = Store::open(&folder("closing")).unwrap();
        s.write(&[run(1, "a.exe")], &[period(1, 0, 10, Some(1), Ended::Switched)], &[], &[]).unwrap();
        s.write(&[RunInfo { closed: Some(50), ..run(1, "a.exe") }], &[], &[], &[]).unwrap();
        assert_eq!((count(&s, "run"), s.db.number("SELECT closed FROM run", &[]).unwrap()), (1, Some(50)));
        assert!(s.known.runs.is_empty(), "a closed program is forgotten");
    }

    #[test]
    fn gaps_have_no_name() {
        let mut s = Store::open(&folder("gaps")).unwrap();
        s.write(&[], &[period(1, 0, 10, None, Ended::Switched)], &[], &[]).unwrap();
        assert_eq!((count(&s, "focus"), count(&s, "app")), (1, 0));
        assert_eq!(day(&s, 0), (0, 0));
    }

    #[test]
    fn forgetting_old_rows() {
        let mut s = filled(&folder("old"));
        s.forget_older(7500).unwrap();
        assert_eq!((count(&s, "focus"), count(&s, "detail"), count(&s, "text")), (1, 0, 0));
        assert_eq!((apps(&s), count(&s, "run")), (vec!["a.exe".to_owned()], 1));
        // A program that is still open can come to the front again.
        s.write(&[], &[period(9, 9000, 9500, Some(2), Ended::Switched)], &[], &[]).unwrap();
        assert_eq!(apps(&s), ["a.exe", "b.exe"]);
    }

    fn apps_like(text: &str) -> Rules {
        Rules::new(Kind::Apps, text)
    }

    #[test]
    fn forgetting_an_app() {
        let mut s = filled(&folder("app"));
        s.forget_named(Kind::Apps, |n| apps_like("A.EXE").matches(n)).unwrap();
        assert_eq!((apps(&s), count(&s, "focus"), count(&s, "detail")), (vec!["b.exe".to_owned()], 1, 1));
        assert_eq!(s.db.rows("SELECT text FROM text", &[], |r| r.text(0)).unwrap(), [Some("other.txt".into())]);
        s.forget_named(Kind::Apps, |n| apps_like("never-seen.exe\n! b.exe\n/(b/").matches(n)).unwrap();
        assert_eq!(apps(&s), ["b.exe"]);
        s.forget_named(Kind::Apps, |n| apps_like("*.exe").matches(n)).unwrap();
        assert_eq!(count(&s, "app"), 0);
    }

    fn files_contain(path: &Path, text: &str) -> bool {
        ["usage.db", "usage.db-wal"].iter().any(|f| {
            fs::read(path.with_file_name(f))
                .is_ok_and(|b| b.windows(text.len()).any(|w| w == text.as_bytes()))
        })
    }

    #[test]
    fn deleted_text_is_not_in_the_file() {
        let path = folder("traces");
        let mut s = filled(&path);
        assert!(files_contain(&path, "secret-name.pdf"));
        s.forget_named(Kind::Apps, |n| apps_like("a.exe").matches(n)).unwrap();
        assert!(!files_contain(&path, "secret-name.pdf"));
        assert_eq!(count(&s, "focus"), 1);
        // While another program reads, the traces go with the next write after it has finished.
        let mut s = filled(&path);
        let reader = Db::read_only(&path).unwrap();
        reader.run("BEGIN", &[]).unwrap();
        reader.number("SELECT count(*) FROM text", &[]).unwrap();
        s.forget_named(Kind::Apps, |n| apps_like("a.exe").matches(n)).unwrap();
        reader.run("COMMIT", &[]).unwrap();
        s.write(&[], &[period(9, 1, 2, None, Ended::Quit)], &[], &[]).unwrap();
        assert!(!files_contain(&path, "secret-name.pdf"));
    }

    #[test]
    fn delete_all_removes_the_files() {
        let path = folder("delete");
        drop(filled(&path));
        delete_all(&path).unwrap();
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 0);
        delete_all(&path).unwrap();
        assert!(!path.exists(), "nothing to delete makes no file");
    }

    #[test]
    fn delete_all_while_someone_reads() {
        let path = folder("delete-read");
        drop(filled(&path));
        let reader = Db::read_only(&path).unwrap();
        assert_eq!(reader.number("SELECT count(*) FROM focus", &[]).unwrap(), Some(3));
        delete_all(&path).unwrap();
        assert_eq!(reader.number("SELECT count(*) FROM focus", &[]).unwrap(), Some(0));
        drop(reader);
        assert!(!files_contain(&path, "secret-name.pdf"));
    }

    #[test]
    fn a_damaged_file_is_set_aside() {
        let path = folder("damaged");
        fs::write(&path, "oops ".repeat(500)).unwrap();
        let s = Store::open(&path).unwrap();
        assert_eq!(count(&s, "focus"), 0);
        assert!(fs::read_to_string(path.with_file_name("usage.damaged.db")).unwrap().starts_with("oops"));
        // It holds names, so deleting an app or old data must not leave it there.
        let copy = path.with_file_name("usage.damaged.db");
        let mut s = s;
        s.forget_older(1000).unwrap();
        assert!(copy.exists(), "not old enough");
        s.forget_older(i64::MAX).unwrap();
        assert!(!copy.exists());
        fs::write(&copy, "oops").unwrap();
        s.forget_named(Kind::Apps, |n| apps_like("a.exe").matches(n)).unwrap();
        assert!(!copy.exists());
        fs::write(&copy, "oops").unwrap();
        // Delete all data means that file too.
        drop(s);
        delete_all(&path).unwrap();
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 0);
    }

    #[test]
    fn a_file_with_a_hole_is_set_aside() {
        let path = folder("hole");
        drop(filled(&path));
        let mut bytes = fs::read(&path).unwrap();
        bytes[4096..12_288].fill(0xAB);
        fs::write(&path, bytes).unwrap();
        assert_eq!(count(&Store::open(&path).unwrap(), "focus"), 0);
        assert!(path.with_file_name("usage.damaged.db").exists());
    }

    #[test]
    fn a_newer_database_is_left_alone() {
        let path = folder("newer");
        Db::open(&path).unwrap().run("PRAGMA user_version = 99", &[]).unwrap();
        let before = fs::read(&path).unwrap();
        assert!(Store::open(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), before);
    }

    #[test]
    fn a_busy_database_gives_an_error_and_loses_nothing() {
        let path = folder("busy");
        let mut s = filled(&path);
        let other = Db::open(&path).unwrap();
        other.run("BEGIN IMMEDIATE", &[]).unwrap();
        let new = (vec![run(3, "c.exe")], vec![period(9, 9000, 9500, Some(3), Ended::Quit)]);
        assert_eq!(s.write(&new.0, &new.1, &[], &[]).unwrap_err().code, 5);
        other.run("ROLLBACK", &[]).unwrap();
        s.write(&new.0, &new.1, &[], &[]).unwrap();
        assert_eq!((count(&s, "focus"), apps(&s).len()), (4, 3));
    }

    #[test]
    fn no_folder_to_write_in_gives_an_error() {
        let path = folder("no-folder");
        fs::write(path.with_file_name("file"), "").unwrap();
        assert!(Store::open(&path.with_file_name("file").join("usage.db")).is_err());
    }

    #[test]
    fn text_is_never_run_as_sql() {
        let mut s = Store::open(&folder("sql")).unwrap();
        let exe = "x'); DROP TABLE app;--";
        s.write(&[run(1, exe)], &[period(1, 0, 10, Some(1), Ended::Quit)], &[detail(2, 1, 0, 9, exe)], &[]).unwrap();
        assert_eq!(apps(&s), [exe]);
    }

    fn breaks(s: &Store) -> Vec<(String, i64, Option<i64>)> {
        let sql = "SELECT kind, start, stop FROM break ORDER BY start";
        s.db.rows(sql, &[], |r| (r.text(0).unwrap(), r.int(1).unwrap(), r.int(2))).unwrap()
    }

    #[test]
    fn breaks_are_saved_and_go_with_old_rows() {
        let mut s = filled(&folder("breaks"));
        let lock = Break { kind: Rest::Locked, start: 1000, stop: None };
        s.write(&[], &[], &[], std::slice::from_ref(&lock)).unwrap();
        assert_eq!(breaks(&s), [("locked".into(), 1000, None)]);
        let sleep = Break { kind: Rest::Sleep, start: 1000, stop: Some(9000) };
        s.write(&[], &[], &[], &[Break { stop: Some(2000), ..lock }, sleep]).unwrap();
        assert_eq!(breaks(&s), [("locked".into(), 1000, Some(2000)), ("sleep".into(), 1000, Some(9000))]);
        assert_eq!(day(&s, 0), (7, 3), "never counted as use");
        s.forget_named(Kind::Apps, |n| apps_like("a.exe").matches(n)).unwrap();
        assert_eq!(breaks(&s).len(), 2);
        s.forget_older(3000).unwrap();
        assert_eq!(breaks(&s), [("sleep".into(), 1000, Some(9000))]);
    }

    #[test]
    fn a_database_from_before_breaks_is_kept() {
        let path = folder("upgrade");
        let s = filled(&path);
        s.db.run("DROP TABLE break", &[]).unwrap();
        s.db.run("DROP TABLE night", &[]).unwrap();
        s.db.run("PRAGMA user_version = 1", &[]).unwrap();
        drop(s);
        for _ in 0..2 {
            let mut s = Store::open(&path).unwrap();
            s.write(&[], &[], &[], &[Break { kind: Rest::Sleep, start: 1, stop: Some(2) }]).unwrap();
            assert_eq!((count(&s, "focus"), count(&s, "break")), (3, 1));
        }
        let s = Store::open(&path).unwrap();
        s.db.run("DROP TABLE night", &[]).unwrap();
        s.db.run("PRAGMA user_version = 2", &[]).unwrap();
        drop(s);
        let mut s = Store::open(&path).unwrap();
        s.correct_night(20_261_223, Some((1, 2))).unwrap();
        assert_eq!((count(&s, "focus"), count(&s, "break"), s.nights().unwrap().len()), (3, 1, 1));
    }

    #[test]
    fn sites_and_private_windows_are_saved_and_deleted_apart() {
        let path = folder("sites");
        let mut s = filled(&path);
        let private = Detail { key: 9, period: 7, start: 0, stop: 50, shown: Shown::Private };
        s.write(&[run(1, "a.exe")], &[period(7, 0, 100, Some(1), Ended::Quit)], &[private], &[]).unwrap();
        assert_eq!(s.sites().unwrap(), ["other.txt", "secret-name.pdf"]);
        assert!(s.has(true).unwrap() && s.has(false).unwrap());
        let rows = s.read(-1, 10_000).unwrap();
        assert_eq!((rows.stays.len(), rows.sites[0].clone()), (3, Shown::Private));
        s.forget_named(Kind::Sites, |n| Rules::new(Kind::Sites, "er.txt").matches(n)).unwrap();
        assert_eq!(s.sites().unwrap().len(), 2, "part of a name is another site");
        s.forget_named(Kind::Sites, |n| Rules::new(Kind::Sites, "a.txt\n*.txt").matches(n)).unwrap();
        assert_eq!(s.sites().unwrap(), ["secret-name.pdf"]);
        s.forget_details(&Details::Sites).unwrap();
        assert!(!s.has(false).unwrap() && s.has(true).unwrap());
        s.forget_details(&Details::Private).unwrap();
        assert_eq!((count(&s, "detail"), count(&s, "text"), count(&s, "focus")), (0, 0, 4), "the apps' time stays");
        drop(s);
        let bytes = fs::read(&path).unwrap();
        assert!(!bytes.windows(11).any(|w| w == b"secret-name"), "no trace in the file");
        fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn a_part_is_forgotten_and_its_time_stays_with_the_site() {
        let path = folder("parts");
        let mut s = filled(&path);
        let parts = [detail(4, 1, 1000, 2000, "v.org/shorts"), detail(5, 1, 2000, 3000, "v.org/live"), detail(6, 1, 3000, 4000, "u.org")];
        s.write(&[run(1, "a.exe")], &[period(1, 0, 9000, Some(1), Ended::Quit)], &parts, &[]).unwrap();
        assert_eq!(s.sites().unwrap(), ["other.txt", "secret-name.pdf", "u.org", "v.org"], "the parts are not listed");
        assert!(s.has_address("v.org/shorts").unwrap() && !s.has_address("v.org").unwrap());
        s.forget_address("v.org/shorts").unwrap();
        assert!(!s.has_address("v.org/shorts").unwrap() && s.has_address("v.org/live").unwrap());
        assert_eq!((count(&s, "detail"), s.has_address("v.org").unwrap()), (5, true));
        s.forget_address("never.org/seen").unwrap();
        assert!(!s.has_address("never.org").unwrap(), "nothing new stays behind");
        s.forget_named(Kind::Sites, |n| Rules::new(Kind::Sites, "v.org").matches(n)).unwrap();
        assert!(!s.has_address("v.org/live").unwrap(), "the parts go with their site");
        assert!(!files_contain(&path, "v.org/shorts"));
        fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn a_preview_shows_what_is_not_written_and_writes_nothing() {
        let path = folder("preview");
        let mut s = filled(&path);
        s.write(&[run(3, "c.exe")], &[period(8, 8000, 9000, Some(3), Ended::Unfinished)], &[], &[]).unwrap();
        let before = (count(&s, "focus"), count(&s, "app"), fs::metadata(path.with_extension("db-wal")).unwrap().len());
        let runs = [run(9, "new.exe")];
        let periods = [period(8, 8000, 12_000, Some(3), Ended::Switched), period(9, 12_000, 14_000, Some(9), Ended::Unfinished)];
        let details = [detail(10, 9, 12_000, 13_000, "late.org")];
        for _ in 0..3 {
            let rows = s.preview((&runs, &periods, &details), 0, 20_000).unwrap();
            assert_eq!(rows.spans.last().map(|s| (s.start, s.stop)), Some((12_000, 14_000)));
            assert_eq!(rows.spans[rows.spans.len() - 2].stop, 12_000, "the same period, only longer");
            assert_eq!(rows.sites.last(), Some(&Shown::Site("late.org".into())));
        }
        let after = (count(&s, "focus"), count(&s, "app"), fs::metadata(path.with_extension("db-wal")).unwrap().len());
        assert_eq!(after, before, "not even the journal grows");
        s.write(&runs, &periods, &details, &[]).unwrap();
        assert_eq!((count(&s, "focus"), s.sites().unwrap().len()), (5, 3));
        // Another program holds the database: an answer or a fault, but nothing stays half done.
        let other = Db::open(&path).unwrap();
        other.run("BEGIN IMMEDIATE", &[]).unwrap();
        assert!(s.preview((&[], &[], &[]), 0, 1).is_err());
        other.run("ROLLBACK", &[]).unwrap();
        assert!(s.preview((&[], &[], &[]), 0, 1).is_ok());
        fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn hidden_apps_and_their_sites_are_left_out() {
        let path = folder("hide");
        let s = filled(&path);
        let mut rows = s.read(0, 10_000).unwrap();
        let mut settings = UsageSettings::default();
        settings.hidden_apps.add("A.exe");
        rows.hide(&settings);
        assert_eq!(rows.spans.iter().filter(|s| s.app.is_none()).count(), 2);
        assert_eq!(rows.stays.len(), 1);
        settings.hidden_sites = Rules::new(Kind::Sites, "*.pdf\n/txt$/");
        rows.hide(&settings);
        assert_eq!((rows.stays.len(), rows.spans.len()), (0, 3), "the app's time stays");
        drop(s);
        fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn breaks_and_periods_are_written_together_or_not_at_all() {
        let path = folder("together");
        let mut s = filled(&path);
        s.db.run("CREATE TRIGGER full BEFORE INSERT ON focus BEGIN SELECT RAISE(ABORT, 'full'); END", &[]).unwrap();
        let lock = [Break { kind: Rest::Locked, start: 1, stop: None }];
        let new = [period(50, 0, 100, None, Ended::Quit)];
        assert!(s.write(&[], &new, &[], &lock).is_err());
        assert_eq!((count(&s, "focus"), count(&s, "break")), (3, 0));
        s.db.run("DROP TRIGGER full", &[]).unwrap();
        s.write(&[], &new, &[], &lock).unwrap();
        assert_eq!((count(&s, "focus"), count(&s, "break")), (4, 1));
        fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn a_reader_sees_one_moment() {
        let path = folder("moment");
        let mut s = filled(&path);
        let reader = Store::only_read(&path).unwrap();
        let seen = reader.at_once(|| {
            let before = count(&reader, "focus");
            s.write(&[], &[period(50, 0, 100, None, Ended::Quit)], &[], &[])?;
            Ok((before, count(&reader, "focus")))
        });
        assert_eq!(seen, Ok((3, 3)));
        assert_eq!(count(&reader, "focus"), 4);
        fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn a_failed_deletion_changes_nothing_and_links_stay_checked() {
        let path = folder("undone");
        let mut s = filled(&path);
        s.db.run("CREATE TRIGGER kept BEFORE DELETE ON app BEGIN SELECT RAISE(ABORT, 'kept'); END", &[]).unwrap();
        let before = ["app", "run", "focus", "detail", "text"].map(|t| count(&s, t));
        assert!(s.forget_named(Kind::Apps, |_| true).is_err());
        assert_eq!(["app", "run", "focus", "detail", "text"].map(|t| count(&s, t)), before);
        assert!(s.db.run("DELETE FROM focus", &[]).is_err(), "details still point to it");
        fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn links_are_found_without_reading_whole_tables() {
        let path = folder("quick");
        // Also in a database from before there were indexes.
        let s = filled(&path);
        for name in ["detail_focus", "detail_text", "focus_run", "run_app"] {
            s.db.run(&format!("DROP INDEX {name}"), &[]).unwrap();
        }
        drop(s);
        let s = Store::open(&path).unwrap();
        for sql in [
            "DELETE FROM focus WHERE id = 1",
            "DELETE FROM text WHERE id = 1",
            "DELETE FROM run WHERE id = 1",
            "DELETE FROM app WHERE id = 1",
            "SELECT id FROM run WHERE app = 1 AND opened = 2",
        ] {
            let plan = s.db.rows(&format!("EXPLAIN QUERY PLAN {sql}"), &[], |r| r.text(3).unwrap()).unwrap();
            assert!(plan.iter().all(|p| !p.starts_with("SCAN")), "{sql}: {plan:?}");
        }
        fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    const VICTIM: &str = "COUNTLET_WRITES_TO";

    /// Runs in a process of its own, which the next test ends in the middle.
    #[test]
    #[ignore = "only for the next test"]
    fn writes_until_it_is_killed() {
        let Some(path) = std::env::var_os(VICTIM) else { return };
        let mut s = Store::open(Path::new(&path)).unwrap();
        let first = s.newest().unwrap().unwrap_or(0) + 1;
        for at in first..first + 1_000_000 {
            let key = at as u64;
            let shown = Shown::Site(format!("s{}.example", at % 7));
            let detail = Detail { key, period: key, start: at - 1, stop: at, shown };
            let rest = Break { kind: Rest::Sleep, start: at, stop: Some(at) };
            s.write(&[run(key, "a.exe")], &[period(key, at - 1, at, Some(key), Ended::Quit)], &[detail], &[rest]).unwrap();
            println!("done {at}");
            if at % 5 == 0 {
                s.forget_details(&Details::Sites).unwrap();
            }
        }
    }

    #[test]
    fn a_killed_process_loses_nothing_finished_and_leaves_nothing_half_done() {
        use std::io::{BufRead, BufReader};
        let path = folder("killed");
        let mut finished = 0;
        for round in 1..=6 {
            let mut victim = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "usage::store::tests::writes_until_it_is_killed", "--ignored", "--nocapture"])
                .env(VICTIM, &path)
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            let lines = BufReader::new(victim.stdout.take().unwrap()).lines().map_while(Result::ok);
            let mut told = lines.filter_map(|l| l.rsplit_once("done ").and_then(|(_, n)| n.parse::<i64>().ok()));
            finished = told.nth(3 + 7 * round).unwrap();
            victim.kill().unwrap();
            finished = told.last().unwrap_or(finished);
            victim.wait().unwrap();

            let s = Store::open(&path).unwrap();
            let (periods, breaks) = (count(&s, "focus"), count(&s, "break"));
            // The last one may have been written but not told any more.
            assert!((finished..=finished + 1).contains(&periods), "{periods} of {finished}");
            assert_eq!(periods, breaks, "written together");
            assert!(s.db.rows("PRAGMA foreign_key_check", &[], |_| ()).unwrap().is_empty());
        }
        assert!(finished > 100, "{finished}");
        assert!(!damaged(&path).exists());
        fs::remove_dir_all(path.parent().unwrap()).ok();
    }
}
