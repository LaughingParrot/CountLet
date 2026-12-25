//! The saved data as it lies in the database: every table with all of its columns, a few rows at a time.

use super::store::{Fault, Store};
use crate::win::{clock, sqlite::{Row, Value}};
use std::io::{self, Write};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Table {
    Focus,
    Detail,
    Text,
    App,
    Run,
    Break,
    Night,
}

/// What a column holds, and so how it is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// A number or text just as it is saved.
    Plain,
    /// UTC in milliseconds.
    Time,
}

struct Shape {
    name: &'static str,
    /// What its rows are, for the user.
    about: &'static str,
    /// Each with its SQL if that is more than the name, and its part of the width.
    columns: &'static [(&'static str, &'static str, Kind, f32)],
    /// Everything after SELECT and the columns. The newest first.
    rest: &'static str,
    /// Which rows go when one of this table is deleted. What then belongs to nothing goes as well.
    delete: &'static str,
}

/// The rows of one part of a table.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Part {
    pub first: i64,
    /// How many there are in the whole table.
    pub count: i64,
    /// The number by which each can be deleted, and its texts.
    pub rows: Vec<(i64, Vec<String>)>,
}

use Kind::{Plain, Time};

impl Table {
    pub const ALL: [Table; 7] =
        [Table::Focus, Table::Detail, Table::Text, Table::App, Table::Run, Table::Break, Table::Night];

    fn shape(self) -> Shape {
        match self {
            Table::Focus => Shape {
                name: "focus",
                about: "Each time an app was in front, and why that ended. Without a run: not recorded.",
                columns: &[
                    ("id", "f.id", Plain, 0.1),
                    ("start", "f.start", Time, 0.26),
                    ("stop", "f.stop", Time, 0.26),
                    ("run", "f.run || coalesce(' (' || a.file || ')', '')", Plain, 0.25),
                    ("ended", "f.ended", Plain, 0.13),
                ],
                rest: "FROM focus f LEFT JOIN run r ON r.id = f.run LEFT JOIN app a ON a.id = r.app \
                       ORDER BY f.start DESC, f.id DESC",
                delete: "DELETE FROM focus WHERE id = ?1",
            },
            Table::Detail => Shape {
                name: "detail",
                about: "The website, browser page or private window during a time in front. The column page is always empty.",
                columns: &[
                    ("id", "d.id", Plain, 0.1),
                    ("start", "d.start", Time, 0.25),
                    ("stop", "d.stop", Time, 0.25),
                    ("focus", "d.focus", Plain, 0.1),
                    ("text", "d.text || ' (' || CASE t.kind WHEN 'private' THEN t.kind ELSE t.text END || ')'", Plain, 0.23),
                    ("page", "d.page", Plain, 0.07),
                ],
                rest: "FROM detail d LEFT JOIN text t ON t.id = d.text ORDER BY d.start DESC, d.id DESC",
                delete: "DELETE FROM detail WHERE id = ?1",
            },
            Table::Text => Shape {
                name: "text",
                about: "The names of websites and browser pages, and one entry for all private windows.",
                columns: &[("id", "id", Plain, 0.1), ("kind", "kind", Plain, 0.2), ("text", "text", Plain, 0.7)],
                rest: "FROM text ORDER BY id DESC",
                delete: "DELETE FROM detail WHERE text = ?1",
            },
            Table::App => Shape {
                name: "app",
                about: "The apps that were in front. Deleting one deletes all of its time.",
                columns: &[("id", "id", Plain, 0.1), ("file", "file", Plain, 0.4), ("name", "name", Plain, 0.5)],
                rest: "FROM app ORDER BY id DESC",
                delete: "DELETE FROM focus WHERE run IN (SELECT id FROM run WHERE app = ?1)",
            },
            Table::Run => Shape {
                name: "run",
                about: "When an app was opened and closed. Deleting one deletes its time.",
                columns: &[
                    ("id", "r.id", Plain, 0.1),
                    ("app", "r.app || coalesce(' (' || a.file || ')', '')", Plain, 0.35),
                    ("opened", "r.opened", Time, 0.275),
                    ("closed", "r.closed", Time, 0.275),
                ],
                rest: "FROM run r LEFT JOIN app a ON a.id = r.app ORDER BY r.opened DESC, r.id DESC",
                delete: "DELETE FROM focus WHERE run = ?1",
            },
            Table::Break => Shape {
                name: "break",
                about: "When the computer was locked or asleep.",
                columns: &[
                    ("id", "id", Plain, 0.1),
                    ("kind", "kind", Plain, 0.3),
                    ("start", "start", Time, 0.3),
                    ("stop", "stop", Time, 0.3),
                ],
                rest: "FROM break ORDER BY start DESC, id DESC",
                delete: "DELETE FROM break WHERE id = ?1",
            },
            Table::Night => Shape {
                name: "night",
                about: "The nights that you corrected yourself.",
                columns: &[("day", "day", Plain, 0.3), ("start", "start", Time, 0.35), ("stop", "stop", Time, 0.35)],
                rest: "FROM night ORDER BY day DESC",
                delete: "DELETE FROM night WHERE day = ?1",
            },
        }
    }

    pub fn name(self) -> &'static str {
        self.shape().name
    }

    pub fn about(self) -> &'static str {
        self.shape().about
    }

    /// The names of the columns and their parts of the width.
    pub fn columns(self) -> impl Iterator<Item = (&'static str, f32)> {
        self.shape().columns.iter().map(|c| (c.0, c.3))
    }

    fn select(self) -> String {
        let s = self.shape();
        let columns: Vec<_> = s.columns.iter().map(|c| c.1).collect();
        format!("SELECT {} {}", columns.join(", "), s.rest)
    }

    fn texts(self, r: &Row) -> Vec<String> {
        let text = |(i, c): (usize, &(&str, &str, Kind, f32))| match c.2 {
            Kind::Plain => r.text(i as i32).unwrap_or_default(),
            Kind::Time => r.int(i as i32).map(exact).unwrap_or_default(),
        };
        self.shape().columns.iter().enumerate().map(text).collect()
    }
}

/// "2026-12-24 11:31:58.915" on the clock of this computer.
fn exact(ms: i64) -> String {
    let Some(t) = clock::local(ms) else { return ms.to_string() };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds
    )
}

/// One field of a CSV file. A spreadsheet would run a text that begins like a formula, so that gets a mark before it.
fn field(text: &str) -> String {
    let text = if text.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{text}") } else { text.to_owned() };
    if text.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text
    }
}

impl Store {
    /// At most `size` rows, starting at `first`, or the last ones if there are not that many any more.
    pub fn part(&self, table: Table, first: i64, size: i64) -> Result<Part, Fault> {
        self.at_once(|| {
            let count = self.db.number(&format!("SELECT count(*) FROM {}", table.name()), &[])?.unwrap_or(0);
            let last = (count - 1).max(0) / size * size;
            let first = first.clamp(0, last);
            let sql = format!("{} LIMIT ?1 OFFSET ?2", table.select());
            let values = [Value::Int(size), Value::Int(first)];
            // The first column is always the number of the row.
            let rows = self.db.rows(&sql, &values, |r| (r.int(0).unwrap_or(0), table.texts(r)))?;
            Ok(Part { first, count, rows })
        })
    }

    /// Deletes one row, what belongs to it, and what then belongs to nothing.
    pub fn delete_row(&mut self, table: Table, id: i64) -> Result<(), Fault> {
        self.forget(table.shape().delete, &[Value::Int(id)])
    }

    /// Writes a whole table as text that spreadsheets can open. Row by row, so its size does not matter.
    pub fn write_csv(&self, table: Table, to: &mut impl Write) -> io::Result<()> {
        let mut done = Ok(());
        let mut line = |fields: Vec<String>| {
            if done.is_ok() {
                let fields: Vec<_> = fields.iter().map(|f| field(f)).collect();
                done = write!(to, "{}\r\n", fields.join(","));
            }
        };
        // The mark at the start tells Excel that this is UTF-8.
        let mut names: Vec<_> = table.columns().map(|c| c.0.to_owned()).collect();
        names[0].insert(0, '\u{feff}');
        line(names);
        let read = self.at_once(|| self.db.rows(&table.select(), &[], |r| line(table.texts(r))));
        read.map_err(|f| io::Error::other(f.text))?;
        done
    }
}

#[cfg(test)]
mod tests {
    use super::{super::store::{Break, Details, Rest, RunInfo}, *};
    use countlet_core::{
        browser::Shown,
        usage::{Detail, Ended, Period},
    };
    use std::{fs, path::PathBuf};

    /// Three apps, one of them with a website and a private window, a break and a night.
    fn filled(name: &str) -> (Store, PathBuf) {
        let dir = std::env::temp_dir().join(format!("countlet-raw-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut s = Store::open(&dir.join("usage.db")).unwrap();
        let run = |id: u64, exe: &str| RunInfo { id, exe: exe.into(), name: "=N, \"x\"".into(), opened: 5, closed: None };
        let period = |key: u64, run: Option<u64>| Period { key, start: key as i64 * 1000, stop: key as i64 * 1000 + 500, run, ended: Ended::Switched };
        let detail = |key, period, shown| Detail { key, period, start: 1, stop: 2, shown };
        s.write(
            &[run(1, "a.exe"), run(2, "b.exe"), run(3, "c.exe")],
            &[period(1, Some(1)), period(2, Some(2)), period(3, Some(3)), period(4, None), period(5, Some(1))],
            &[detail(1, 1, Shown::Site("a.org".into())), detail(2, 1, Shown::Private)],
            &[Break { kind: Rest::Locked, start: 7, stop: None }],
        )
        .unwrap();
        s.correct_night(20_261_223, Some((1, 2))).unwrap();
        (s, dir)
    }

    #[test]
    fn nothing_that_is_saved_is_left_out() {
        let (s, dir) = filled("all");
        let sql = "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name";
        let mut names: Vec<_> = Table::ALL.iter().map(|t| Some(t.name().to_owned())).collect();
        names.sort();
        assert_eq!(s.db.rows(sql, &[], |r| r.text(0)).unwrap(), names);
        for t in Table::ALL {
            let saved = s.db.rows(&format!("PRAGMA table_info({})", t.name()), &[], |r| r.text(1).unwrap()).unwrap();
            let mut shown: Vec<_> = t.columns().map(|c| c.0.to_owned()).collect();
            let mut saved = saved;
            shown.sort();
            saved.sort();
            assert_eq!(shown, saved, "{t:?}");
            assert!((t.columns().map(|c| c.1).sum::<f32>() - 1.0).abs() < 1e-4, "{t:?} fills the width");
            assert_eq!(s.part(t, 0, 10).unwrap().count as usize, s.part(t, 0, 10).unwrap().rows.len());
        }
        drop(s);
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_table_comes_in_parts_with_the_newest_first() {
        let (s, dir) = filled("parts");
        let p = s.part(Table::Focus, 0, 2).unwrap();
        assert_eq!((p.first, p.count, p.rows.len()), (0, 5, 2));
        assert_eq!((p.rows[0].1[3].as_str(), p.rows[1].1[3].as_str()), ("1 (a.exe)", ""));
        assert_eq!((p.rows[0].1[1].len(), p.rows[0].1[4].as_str()), (23, "switched"));
        assert!(p.rows[0].1[2].ends_with(".500"));
        let end = s.part(Table::Focus, 4, 2).unwrap();
        assert_eq!((end.first, end.rows.len()), (4, 1));
        // The rows after it are gone meanwhile, or the number is wrong.
        assert_eq!(s.part(Table::Focus, 400, 2).unwrap(), end);
        assert_eq!(s.part(Table::Focus, -3, 2).unwrap(), p);
        assert_eq!(s.part(Table::Detail, 0, 9).unwrap().rows.iter().map(|r| r.1[4].clone()).collect::<Vec<_>>(), ["2 (private)", "1 (a.org)"]);
        assert_eq!(s.part(Table::Break, 0, 9).unwrap().rows[0].1[3], "", "not over yet");
        drop(s);
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn one_entry_goes_with_what_belongs_to_it() {
        let (mut s, dir) = filled("delete");
        let count = |s: &Store| Table::ALL.map(|t| s.part(t, 0, 1).unwrap().count);
        assert_eq!(count(&s), [5, 2, 2, 3, 3, 1, 1]);
        s.delete_row(Table::Text, 1).unwrap();
        assert_eq!(count(&s), [5, 1, 1, 3, 3, 1, 1], "the website is gone, the app's time stays");
        s.delete_row(Table::App, 1).unwrap();
        assert_eq!(count(&s), [3, 0, 0, 2, 2, 1, 1]);
        s.delete_row(Table::Run, 2).unwrap();
        assert_eq!(count(&s), [2, 0, 0, 1, 1, 1, 1]);
        s.delete_row(Table::Focus, 4).unwrap();
        s.delete_row(Table::Break, 1).unwrap();
        s.delete_row(Table::Night, 20_261_223).unwrap();
        s.delete_row(Table::Focus, 999).unwrap();
        assert_eq!(count(&s), [1, 0, 0, 1, 1, 0, 0]);
        assert!(!s.has(Details::Private == Details::Sites).unwrap());
        let empty = s.part(Table::Night, 50, 10).unwrap();
        assert_eq!((empty.first, empty.count, empty.rows.len()), (0, 0, 0));
        drop(s);
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_table_as_text_for_spreadsheets() {
        let (s, dir) = filled("csv");
        let mut file = Vec::new();
        s.write_csv(Table::App, &mut file).unwrap();
        let text = String::from_utf8(file).unwrap();
        let lines: Vec<_> = text.split("\r\n").collect();
        assert_eq!((lines.len(), lines[0]), (5, "\u{feff}id,file,name"));
        assert_eq!(lines[3], "1,a.exe,\"'=N, \"\"x\"\"\"", "never a formula");
        for (plain, safe) in [("-1", "'-1"), ("@x", "'@x"), ("a\nb", "\"a\nb\""), ("", ""), ("ü 1", "ü 1")] {
            assert_eq!(field(plain), safe);
        }
        // A full disk is told.
        struct Full;
        impl Write for Full {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::ErrorKind::StorageFull.into())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        assert_eq!(s.write_csv(Table::App, &mut Full).unwrap_err().kind(), io::ErrorKind::StorageFull);
        drop(s);
        fs::remove_dir_all(dir).ok();
    }
}
