use super::*;
use countlet_core::{browser::Shown, rules::{Kind, Rules}, settings::UsageSettings, usage::Ended};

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
