//! What is recorded, what is shown of it, what the user excludes or deletes, and data that cannot be read.
//! The recording has its own thread and the real clock. So most scenarios read what an earlier time has left.

use super::desk::{scenario, Desk, HOUR, MINUTE, SECOND};
use crate::{
    usage::{
        browsers::Connected,
        store::{Break, Rest, RunInfo, Store},
        AppRow, Report,
    },
    win::{hub::News, link, sqlite::Db},
};
use countlet_core::{
    browser::Shown,
    settings::Keep,
    usage::{Detail, Ended, Period},
};
use slint::Model;
use std::{fs, time::Duration};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    System::DataExchange::COPYDATASTRUCT,
    UI::WindowsAndMessaging::*,
};

const MIN: i64 = 60_000;
const DAY: i64 = 24 * 60 * MIN;

/// An app, the minute at which it came to the front, for how many minutes, and what it showed.
type Seed<'a> = (&'a str, i64, i64, Option<&'a str>);

fn data(d: &Desk) -> std::path::PathBuf {
    d.local().join("usage.db")
}

/// Leaves a database with these periods, in minutes of today.
fn seed(d: &Desk, all: &[Seed]) {
    d.use_real_clock();
    let today = crate::win::clock::day_start();
    let mut store = Store::open(&data(d)).unwrap();
    let (mut runs, mut periods, mut details) = (Vec::new(), Vec::new(), Vec::new());
    for (i, (app, at, mins, site)) in all.iter().enumerate() {
        let (key, start) = (i as u64 + 1, today + at * MIN);
        let stop = start + mins * MIN;
        runs.push(RunInfo { id: key, exe: format!("{app}.exe"), name: app.to_uppercase(), opened: start, closed: Some(stop) });
        periods.push(Period { key, start, stop, run: Some(key), ended: Ended::Switched });
        if let Some(s) = site {
            let shown = match s.strip_prefix("page:") {
                Some(word) => Shown::Page(word.into()),
                None if s.is_empty() => Shown::Private,
                None => Shown::Site((*s).into()),
            };
            details.push(Detail { key, period: key, start, stop, shown });
        }
    }
    let locked = Break { kind: Rest::Locked, start: today - DAY, stop: Some(today - DAY + MIN) };
    store.write(&runs, &periods, &details, &[locked]).unwrap();
}

/// Opens the page and waits for its figures.
fn look(d: &Desk) {
    d.open_settings();
    d.live(|l| l.invoke_list_apps());
    d.live(|l| l.invoke_list_sites());
    d.live(|l| l.invoke_look_at_rings());
    d.until("the figures are there", || d.live(|l| l.get_usage_total()) != "–");
    d.until("the apps are known", || d.app().tracking.known.apps.borrow().iter().any(|r| r.recorded));
}

fn total(d: &Desk) -> String {
    d.live(|l| l.get_usage_total()).into()
}

/// There are figures, and nothing is in them.
fn is_empty(d: &Desk) -> bool {
    total(d) != "–" && d.live(|l| l.get_usage_slices()).row_count() == 0
}

fn rows(d: &Desk) -> Vec<(String, String)> {
    d.live(|l| l.get_report_rows()).iter().map(|r| (r.name.into(), r.time.into())).collect()
}

fn pair(a: &str, b: &str) -> (String, String) {
    (a.into(), b.into())
}

// ---- Recording ----

scenario!(recording_starts_only_when_it_is_wanted, |d| {
    d.use_real_clock();
    d.run(HOUR);
    assert!(!data(d).exists(), "nothing is recorded unasked");
    d.open_settings();
    d.live(|l| l.invoke_set_usage(true));
    d.until("the database is there", || data(d).exists());
    assert!(d.kept().usage.on && d.live(|l| l.get_usage_trouble()).is_empty());
    d.live(|l| l.invoke_set_usage(false));
    assert!(!d.kept().usage.on);
    // Again and again, faster than the recording can begin.
    for i in 0..50 {
        d.live(|l| l.invoke_set_usage(i % 2 == 0));
    }
    assert!(!d.kept().usage.on);
    d.live(|l| l.invoke_set_usage(true));
});

scenario!(a_pause_from_an_earlier_version_ends_at_its_time, |d| {
    d.use_real_clock();
    d.close();
    d.prepare(|s| (s.usage.on, s.usage.paused_until) = (true, Some(crate::win::clock::utc() + HOUR.as_millis() as i64)));
    d.open();
    d.open_settings();
    assert!(d.live(|l| l.get_usage_off()).starts_with("Tracking off until "));
    d.run(59 * MINUTE);
    assert!(d.kept().usage.paused_until.is_some());
    d.run(2 * MINUTE);
    assert_eq!((d.kept().usage.paused_until, d.live(|l| l.get_usage_off())), (None, "".into()));
    d.live(|l| l.invoke_freeze(1));
    // The user puts the clock two days ahead.
    d.win.wall.set(d.win.wall.get() + 2 * DAY);
    d.run(61 * SECOND);
    assert_eq!(d.kept().frozen_until, None);
});

/// The hidden window of the thread that records in this process.
pub fn recorder() -> HWND {
    find_recorder().expect("nothing records")
}

pub fn find_recorder() -> Option<HWND> {
    // Other scenarios have such windows too. When one of them closes during the walk, it breaks off there.
    (0..20).find_map(|_| {
        let mut last = None;
        while let Ok(w) = unsafe { FindWindowExW(None, last, link::TRACKER, None) } {
            let mut id = 0;
            unsafe { GetWindowThreadProcessId(w, Some(&mut id)) };
            if id == std::process::id() {
                return Some(w);
            }
            last = Some(w);
        }
        None
    })
}

scenario!(a_lock_and_sleep_are_written_down, |d| {
    d.use_real_clock();
    d.open_settings();
    d.live(|l| l.invoke_set_usage(true));
    d.until("it records", || data(d).exists() && find_recorder().is_some());
    let send = |message, w: u32| unsafe { SendMessageW(recorder(), message, Some(WPARAM(w as usize)), Some(LPARAM(0))) };
    let kinds = || {
        Db::open(&data(d)).and_then(|db| db.rows("SELECT kind FROM break WHERE stop IS NOT NULL ORDER BY start", &[], |r| r.text(0).unwrap()))
    };
    send(WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK);
    std::thread::sleep(Duration::from_millis(50));
    send(WM_WTSSESSION_CHANGE, WTS_SESSION_UNLOCK);
    send(WM_POWERBROADCAST, PBT_APMSUSPEND);
    std::thread::sleep(Duration::from_millis(50));
    send(WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC);
    send(WM_WTSSESSION_CHANGE, 999);
    // Asking for anything writes what is in memory.
    d.live(|l| l.invoke_set_usage(false));
    d.until("both are written", || kinds().is_ok_and(|k| k == ["locked", "sleep"]));
});

scenario!(any_program_can_send_anything_as_a_browser, closed |d| {
    d.prepare(|s| (s.usage.on, s.usage.sites) = (true, true));
    d.use_real_clock();
    d.open();
    d.open_settings();
    d.live(|l| l.invoke_look_at_rings());
    d.until("it records", || data(d).exists() && find_recorder().is_some());
    let page = 0x436F_756E;
    let send = |kind: usize, text: &[u8]| {
        let c = COPYDATASTRUCT { dwData: kind, cbData: text.len() as u32, lpData: text.as_ptr() as _ };
        unsafe { SendMessageW(recorder(), WM_COPYDATA, Some(WPARAM(77)), Some(LPARAM(&raw const c as isize))) };
    };
    let long = [b"a.exe\n".as_slice(), &[b'x'; 100_000]].concat();
    for bad in [&b""[..], b"\n", b"a.exe", b"a.exe\n{", b"\xFF\n{\"is\":\"ask\"}", &long] {
        send(page, bad);
        send(12345, bad);
    }
    unsafe { SendMessageW(recorder(), WM_COPYDATA, Some(WPARAM(77)), Some(LPARAM(0))) };
    send(page, br#"chrome.exe
{"is":"site","site":"shop.example"}"#);
    d.until("the browser is known", || !d.live(|l| l.get_browsers()).is_empty());
    let browsers = d.app().tracking.known.browsers.borrow().clone();
    assert_eq!((browsers.len(), browsers[0].exe.as_str(), browsers[0].private, browsers[0].relays.len()), (1, "chrome.exe", None, 1));
    for said in [
        &br#"{"is":"access","private":false}"#[..],
        br#"{"is":"page","page":"wallet"}"#,
        br#"{"is":"answer","page":"wallet","category":"X"}"#,
    ] {
        send(page, &[b"chrome.exe\n", said].concat());
    }
    d.until("private windows are not allowed", || d.live(|l| l.get_private_text()) == "No browser is connected yet"
        || d.live(|l| l.get_private_text()).contains("Not allowed yet"));
    assert_eq!(d.kept().usage.pages.words().count(), 0, "no program can say where a page counts");
    send(page + 1, b"");
    d.until("it is gone", || d.live(|l| l.get_browsers()).is_empty());
});

scenario!(the_time_until_someone_counts_as_away, |d| {
    d.open_settings();
    for (typed, kept) in [(0, 1), (7, 7), (i32::MAX, countlet_core::settings::MAX_AWAY_MINS)] {
        d.live(|l| l.invoke_set_away(typed));
        assert_eq!(d.kept().usage.away_mins, kept);
    }
});

// ---- Figures ----

scenario!(a_short_visit_is_not_an_empty_day, closed |d| {
    d.use_real_clock();
    let start = crate::win::clock::day_start() + MIN;
    let stop = start + 1000;
    let run = RunInfo { id: 1, exe: "a.exe".into(), name: "A".into(), opened: start, closed: Some(stop) };
    let period = Period { key: 1, start, stop, run: Some(1), ended: Ended::Switched };
    Store::open(&data(d)).unwrap().write(&[run], &[period], &[], &[]).unwrap();
    d.open();
    look(d);
    d.live(|l| l.invoke_look_at_report());
    d.until("the visit is counted", || rows(d).len() == 1);
    assert_eq!(d.live(|l| l.get_report_blocks()).row_count(), 0);
    assert_eq!(d.live(|l| l.get_report_empty()), "Visits were too short to show on the timeline.");
});

scenario!(the_figures_of_a_day_and_a_week, closed |d| {
    seed(d, &[("a", 10, 60, None), ("b", 70, 30, None), ("a", 100, 15, None), ("b", 5 - 3 * 1440, 120, None)]);
    d.open();
    look(d);
    assert_eq!((total(d).as_str(), d.live(|l| l.get_usage_visits())), ("1 h 45 min", "3".into()));
    let slices: Vec<_> = d.live(|l| l.get_usage_slices()).iter().map(|s| (s.name.to_string(), s.share.to_string())).collect();
    assert_eq!(slices, [pair("A", "71%"), pair("B", "29%")]);
    d.live(|l| l.invoke_look_at_report());
    d.until("the report is there", || rows(d).len() == 2);
    assert_eq!(rows(d), [pair("A", "1 h 15 min"), pair("B", "30 min")]);
    assert_eq!(d.live(|l| l.get_report_longest()), "1 h 45 min");
    d.live(|l| l.invoke_choose_report_week(true));
    d.until("the week is there", || d.live(|l| l.get_report_time()) != "–");
    assert_eq!(rows(d), [pair("B", "2 h 30 min"), pair("A", "1 h 15 min")]);
    let days: Vec<_> = d.live(|l| l.get_report_days()).iter().map(|x| x.part > 0.0).collect();
    assert_eq!(days, [false, false, false, true, false, false, true]);
    d.live(|l| l.invoke_choose_report_week(false));
    assert_eq!(rows(d)[0].0, "A", "at once, without waiting");
    d.draw();
});

scenario!(more_apps_than_there_is_room_for, closed |d| {
    let names: Vec<_> = (0..40).map(|i| format!("app{i:02}")).collect();
    let all: Vec<Seed> = names.iter().enumerate().map(|(i, n)| (n.as_str(), i as i64 * 10, 9 - i as i64 / 5, None)).collect();
    seed(d, &all);
    d.open();
    look(d);
    let slices = d.live(|l| l.get_usage_slices());
    assert_eq!(slices.row_count(), 6);
    assert_eq!(slices.row_data(5).unwrap().name, "Other (35 apps)");
    let whole: f32 = slices.iter().map(|s| s.length).sum();
    assert!((whole - 1.0).abs() < 0.01, "{whole}");
    d.live(|l| l.invoke_look_at_report());
    d.until("the report is there", || !rows(d).is_empty());
    assert_eq!((rows(d).len(), rows(d)[29].0.as_str()), (30, "11 others"));
});

scenario!(the_ring_stands_still_under_the_mouse, closed |d| {
    seed(d, &[("a", 10, 60, None)]);
    d.open();
    look(d);
    d.live(|l| l.invoke_hold_usage(true));
    let mut store = Store::open(&data(d)).unwrap();
    store.forget_older(i64::MAX).unwrap();
    d.live(|l| l.invoke_look_at_rings());
    std::thread::sleep(Duration::from_millis(200));
    d.run(SECOND);
    assert_eq!(total(d), "1 h 0 min");
    d.live(|l| l.invoke_hold_usage(false));
    d.until("it is up to date", || is_empty(d));
});

/// The names in the report with how far they are moved in.
fn unnamed(d: &Desk) -> Vec<bool> {
    d.live(|l| l.get_report_rows()).iter().map(|r| r.unnamed).collect()
}

fn lines(d: &Desk) -> Vec<String> {
    let line = |r: crate::ReportRow| format!("{}{} {}", "- ".repeat(r.level as usize), r.name, r.time);
    d.live(|l| l.get_report_rows()).iter().map(line).collect()
}

scenario!(the_report_shows_icons_if_the_user_wants_them, closed |d| {
    seed(d, &[("chrome", 0, 20, Some("v.org")), ("gone", 30, 5, None)]);
    d.prepare(|s| s.usage.sites = true);
    d.open();
    d.open_settings();
    let signs = |d: &Desk| -> Vec<(String, bool, bool)> {
        d.live(|l| l.get_report_rows()).iter().map(|r| (r.letter.into(), r.icon.size().width > 0, r.site)).collect()
    };
    let wanted = |d: &Desk| d.win.icons_wanted.borrow().len();
    d.live(|l| l.invoke_look_at_report());
    d.until("the report is there", || rows(d).len() == 2);
    assert_eq!(wanted(d), 0, "nobody looks at the report");
    d.app().views.open_page(crate::PageName::Report);
    d.live(|l| l.invoke_look_at_report());
    d.until("the icons are there", || signs(d)[0].1);
    assert_eq!(signs(d), [("C".into(), true, false), ("G".into(), true, false)]);
    d.live(|l| l.invoke_look_at_report());
    d.run(SECOND);
    assert_eq!(wanted(d), 2, "each is looked for once");
    d.live(|l| l.invoke_choose_report_sites(true));
    assert_eq!(signs(d), [("V".into(), false, true)], "nothing tells what a website looks like");
    d.live(|l| l.invoke_choose_report_sites(false));
    d.live(|l| l.invoke_show_report_icons(false));
    assert!(!d.kept().usage.icons && signs(d).iter().all(|s| s.0.is_empty() && !s.1));
    d.live(|l| l.invoke_show_report_icons(true));
    assert!(signs(d).iter().all(|s| s.1));
});

scenario!(a_browser_opens_to_what_it_showed, closed |d| {
    seed(d, &[
        ("chrome", 0, 20, Some("v.org")), ("chrome", 20, 10, Some("")), ("notes", 30, 5, None),
        ("chrome", 40, 15, Some("v.org/shorts")), ("chrome", 60, 5, None), ("chrome", 65, 3, Some("page:newtab")),
        ("chrome", 68, 2, Some("page:wallet")),
    ]);
    d.prepare(|s| (s.usage.sites, s.usage.private) = (true, true));
    d.open();
    look(d);
    d.live(|l| l.invoke_look_at_report());
    d.until("the report is there", || !rows(d).is_empty());
    assert_eq!(lines(d), ["CHROME 55 min", "NOTES 5 min"]);
    d.live(|l| l.invoke_turn_report_line(0));
    let whole = [
        "CHROME 55 min", "- Websites 35 min", "- - v.org 35 min", "- Browser pages 3 min", "- - New tab 3 min",
        "- Private windows 10 min", "- Miscellaneous 7 min", "NOTES 5 min",
    ];
    assert_eq!(lines(d), whole);
    // The user says where the page counts whose name says nothing.
    assert_eq!(unnamed(d), [false, false, false, false, false, false, true, false]);
    d.live(|l| l.invoke_look_at_pages());
    d.until("the pages are known", || d.live(|l| l.get_page_words()).row_count() == 2);
    assert!(d.live(|l| l.invoke_name_page(1, " ".into())).contains("name"));
    assert_eq!(d.live(|l| l.invoke_name_page(1, "Money".into())), "");
    d.until("it has its own line", || {
        d.live(|l| l.invoke_look_at_report());
        lines(d).contains(&"- - Money 2 min".into())
    });
    let miscellaneous = |d: &Desk| d.live(|l| l.invoke_place_page(1, 0));
    miscellaneous(d);
    d.until("it is gone again", || {
        d.live(|l| l.invoke_look_at_report());
        lines(d) == whole
    });
    assert!(unnamed(d).iter().all(|u| !u));
    for (i, place) in [(-1, 0), (9, 0), (0, -1), (0, 99), (0, d.live(|l| l.get_page_places()).row_count() as i32 - 1)] {
        d.live(|l| l.invoke_place_page(i, place));
    }
    assert_eq!(d.kept().usage.pages.words().collect::<Vec<_>>(), ["wallet"]);
    d.live(|l| l.invoke_turn_report_line(2));
    assert_eq!(lines(d)[3..5], ["- - - /shorts 15 min", "- - - Other pages 20 min"]);
    d.draw();
    // It stays open while new figures come, and what nothing is in cannot be opened.
    d.live(|l| l.invoke_look_at_report());
    d.live(|l| l.invoke_turn_report_line(7));
    for wrong in [-1, 99, i32::MAX] {
        d.live(|l| l.invoke_turn_report_line(wrong));
    }
    std::thread::sleep(Duration::from_millis(100));
    d.run(SECOND);
    assert_eq!(lines(d).len(), 10);
    d.live(|l| l.invoke_choose_report_sites(true));
    assert_eq!(lines(d), ["v.org 35 min"], "nothing else is a website");
    d.live(|l| l.invoke_choose_report_sites(false));
    d.live(|l| l.invoke_turn_report_line(0));
    assert_eq!(lines(d).len(), 2);
});

scenario!(a_slice_of_the_ring_opens_the_report_there, closed |d| {
    seed(d, &[("a", 10, 60, None), ("web", 70, 30, Some("shop.example"))]);
    d.open();
    look(d);
    d.live(|l| l.invoke_choose_report_week(true));
    d.live(|l| l.invoke_choose_report_sites(true));
    let turn = d.live(|l| l.get_marked_turn());
    d.live(|l| l.invoke_open_report(1));
    assert_eq!((d.page(), lines(d)), (crate::PageName::Report, vec!["A 1 h 0 min".into(), "WEB 30 min".into(), "- Websites 30 min".into(), "- - shop.example 30 min".into()]));
    assert_eq!(d.live(|l| (l.get_report_marked(), l.get_marked_turn() - turn)), (1, 1));
    assert!(!d.live(|l| l.get_report_week() || l.get_report_sites()));
    d.draw();
    d.run(3 * SECOND);
    assert_eq!(d.live(|l| l.get_report_marked()), -1, "marked only for a moment");
    for wrong in [-1, 77, i32::MIN] {
        d.live(|l| l.invoke_open_report(wrong));
        assert_eq!(d.live(|l| (l.get_report_marked(), l.get_marked_turn() - turn)), (-1, 1));
    }
});

scenario!(the_figures_follow_while_they_are_in_view, closed |d| {
    seed(d, &[("a", 0, 10, None)]);
    d.open();
    look(d);
    let mut store = Store::open(&data(d)).unwrap();
    store.forget_older(i64::MAX).unwrap();
    d.live(|l| l.invoke_look_at_rings());
    d.until("they are up to date", || is_empty(d));
    drop(store);
    // Nobody can see them, so nothing is read.
    d.win.settings_minimised.set(true);
    fs::remove_file(data(d)).unwrap();
    seed(d, &[("a", 0, 7, None)]);
    d.live(|l| l.invoke_look_at_rings());
    std::thread::sleep(Duration::from_millis(150));
    d.run(SECOND);
    assert!(is_empty(d));
    d.win.settings_minimised.set(false);
    d.live(|l| l.invoke_look_at_rings());
    d.until("they are up to date again", || total(d) == "7 min");
});

scenario!(a_pause_of_any_length, |d| {
    d.use_real_clock();
    d.open_settings();
    d.live(|l| l.invoke_pause_care_for(0, 0));
    assert_eq!(d.kept().health.paused_until, None, "no time, no pause");
    assert!(d.live(|l| l.invoke_pause_end(3, 20)).starts_with("Until "));
    d.live(|l| l.invoke_pause_care_for(3, 20));
    assert!(d.live(|l| l.get_care_paused()).starts_with("Until "));
    d.run(3 * HOUR + 19 * MINUTE);
    assert!(d.kept().health.paused_until.is_some());
    d.run(2 * MINUTE);
    assert_eq!(d.kept().health.paused_until, None);
    d.draw();
});

// ---- The saved data as it is ----

scenario!(the_saved_data_can_be_read_saved_and_deleted, closed |d| {
    let all: Vec<Seed> = (0..60).map(|i| ("web", i * 2, 1, (i == 59).then_some("shop.example"))).collect();
    seed(d, &all);
    d.open();
    look(d);
    let shown = |d: &Desk| d.live(|l| (l.get_data_rows().row_count(), l.get_data_place().to_string()));
    d.live(|l| l.invoke_open_data(0));
    d.until("the rows are there", || shown(d).0 == 50);
    assert_eq!((shown(d).1.as_str(), d.live(|l| (l.get_data_back(), l.get_data_on()))), ("1 to 50 of 60", (false, true)));
    d.live(|l| l.invoke_go_in_data(1));
    d.until("the older ones are there", || shown(d) == (10, "51 to 60 of 60".into()));
    assert_eq!(d.live(|l| (l.get_data_back(), l.get_data_on())), (true, false));
    d.draw();
    // One entry goes only after a yes.
    d.live(|l| l.invoke_delete_data(99));
    assert_eq!(d.question(), "");
    d.live(|l| l.invoke_delete_data(3));
    d.answer(0);
    d.live(|l| l.invoke_delete_data(3));
    assert_eq!(d.question(), "Delete this entry?");
    d.answer(1);
    d.until("it is gone", || shown(d) == (9, "51 to 59 of 59".into()));
    // Another table, and a file for a spreadsheet.
    d.live(|l| l.invoke_open_data(2));
    d.until("the names are there", || shown(d) == (1, "1 to 1 of 1".into()));
    let cells = d.live(|l| l.get_data_rows()).row_data(0).unwrap().cells;
    assert_eq!(cells.iter().skip(1).collect::<Vec<_>>(), ["site", "shop.example"]);
    d.live(|l| l.invoke_save_data());
    assert_eq!(d.win.chooses.get(), 1);
    let file = d.local().join("my table.csv");
    d.news(News::PlaceChosen(file.clone()));
    d.until("it says so", || d.said() == "Table saved");
    assert!(fs::read_to_string(&file).unwrap().ends_with(",site,shop.example\r\n"));
    d.news(News::PlaceChosen(d.local().join("no such folder\\x.csv")));
    d.until("it says so", || d.said().starts_with("Couldn't save the table"));
    // Closed, it holds nothing, and an answer that comes late changes nothing.
    d.live(|l| l.invoke_go_in_data(0));
    d.live(|l| l.invoke_close_data());
    std::thread::sleep(Duration::from_millis(100));
    d.run(SECOND);
    assert_eq!(shown(d).0, 0);
    d.news(News::PlaceChosen(file));
    d.live(|l| l.invoke_open_data(-5));
    d.live(|l| l.invoke_open_data(700));
});

scenario!(the_quick_panel_leaves_the_table_in_the_settings_as_it_is, closed |d| {
    let all: Vec<Seed> = (0..60).map(|i| ("web", i * 2, 1, None)).collect();
    seed(d, &all);
    d.open();
    look(d);
    let rows = |d: &Desk| d.live(|l| l.get_data_rows().row_count());
    d.live(|l| l.invoke_open_data(0));
    d.until("the rows are there", || rows(d) == 50);
    d.live_in_panel(|_| {});
    assert!(d.app().views.panel.borrow().is_none());
    assert_eq!(rows(d), 50);
    d.live(|l| l.invoke_go_in_data(1));
    d.until("the older ones are there", || rows(d) == 10);
});

scenario!(chosen_addresses_are_counted_until_they_are_removed, closed |d| {
    seed(d, &[("web", 0, 20, Some("v.org/shorts")), ("web", 20, 10, Some("v.org"))]);
    d.prepare(|s| s.usage.sites = true);
    d.open();
    look(d);
    let add = |text: &str| d.live(|l| l.invoke_track_address(text.into()));
    assert!(!add("v.org").is_empty() && !add("not an address").is_empty());
    assert_eq!(add("https://V.org/Shorts/?a=b#c"), "");
    assert!(!add("v.org/shorts/").is_empty(), "not twice");
    assert_eq!(add("w.org/a/b"), "");
    assert_eq!(d.kept().usage.addresses.into_iter().collect::<Vec<_>>(), ["v.org/shorts", "w.org/a/b"]);
    assert_eq!(d.live(|l| l.get_addresses()).row_count(), 2);
    d.draw();
    // Nothing was saved for the second one, so there is nothing to ask.
    d.live(|l| l.invoke_untrack_address(1));
    d.live(|l| l.invoke_untrack_address(1));
    d.live(|l| l.invoke_untrack_address(-1));
    d.live(|l| l.invoke_untrack_address(0));
    d.until("it asks", || !d.question().is_empty());
    assert_eq!(d.question(), "Delete the saved address?");
    d.answer(1);
    let saved = || Store::open(&data(d)).unwrap().has_address("v.org/shorts").unwrap();
    d.until("it is forgotten", || !saved());
    d.live(|l| l.invoke_look_at_rings());
    d.until("its time stays", || total(d) == "30 min");
});

// ---- Exclusions ----

scenario!(earlier_data_of_an_excluded_app_is_hidden_and_deleted_on_request, closed |d| {
    seed(d, &[("game", 0, 60, None), ("work", 60, 30, None)]);
    d.open();
    look(d);
    d.live(|l| l.invoke_check_rules(0, "GAME.exe".into(), "".into()));
    assert_eq!(d.live(|l| l.get_rules_matches()), "These rules match 1 app you have already recorded.");
    d.live(|l| l.invoke_save_rules("GAME.exe".into(), "".into()));
    d.until("it asks", || !d.question().is_empty());
    assert_eq!(d.question(), "Delete the earlier data too?");
    d.answer(2);
    d.until("it is hidden", || total(d) == "30 min");
    d.live(|l| l.invoke_save_rules("".into(), "".into()));
    d.until("it is still there", || total(d) == "1 h 30 min");
    d.live(|l| l.invoke_save_rules("ga*".into(), "".into()));
    d.until("it asks", || !d.question().is_empty());
    d.answer(1);
    d.until("it is hidden", || total(d) == "30 min");
    d.live(|l| l.invoke_save_rules("".into(), "".into()));
    d.until("it is deleted", || d.app().tracking.known.apps.borrow().iter().all(|r| r.app.exe != "game.exe") || {
        d.live(|l| l.invoke_list_apps());
        false
    });
    d.live(|l| l.invoke_look_at_rings());
    d.until("the figures are there", || total(d) == "30 min");
    assert_eq!(d.question(), "");
});

scenario!(a_rule_for_everything_is_asked_about_and_a_faulty_one_is_not_saved, |d| {
    d.open_settings();
    for faulty in ["/(a/", "ok.exe\n/[/", "/a{99999999}/"] {
        d.live(|l| l.invoke_check_rules(0, faulty.into(), "".into()));
        assert!(!d.live(|l| l.get_rules_fault()).is_empty(), "{faulty}");
        d.live(|l| l.invoke_save_rules(faulty.into(), "".into()));
        assert_eq!(d.kept().usage.hidden_apps.text(), "", "{faulty}");
    }
    d.live(|l| l.invoke_save_rules("".into(), "a.example\n*".into()));
    assert_eq!(d.question(), "Exclude every website?");
    d.answer(0);
    assert_eq!(d.kept().usage.hidden_sites.text(), "");
    d.live(|l| l.invoke_save_rules("".into(), "a.example\n*".into()));
    d.answer(1);
    assert_eq!(d.kept().usage.hidden_sites.text(), "a.example\n*");
    d.live(|l| l.invoke_save_rules("b.exe".into(), "a.example\n*".into()));
    assert_eq!((d.question(), d.kept().usage.hidden_apps.text()), (String::new(), "b.exe"), "it was answered already");
    let long = "x".repeat(5_000) + "\n";
    d.live(|l| l.invoke_check_rules(1, "".into(), long.repeat(20).into()));
    d.draw();
});

scenario!(rules_are_added_from_the_lists, closed |d| {
    seed(d, &[("game", 0, 9, None), ("web", 9, 9, Some("shop.example"))]);
    d.open();
    look(d);
    d.until("the sites are known", || d.app().tracking.known.sites.borrow().len() == 1);
    d.live(|l| l.invoke_check_rules(1, "".into(), "".into()));
    let i = d.live(|l| l.get_apps()).iter().position(|a| a.file == "game.exe").unwrap() as i32;
    assert_eq!(d.live(|l| l.invoke_add_rule(0, i, "a.exe".into())), "a.exe\ngame.exe\n");
    assert_eq!(d.live(|l| l.invoke_add_rule(1, 0, "".into())), "shop.example\n");
    assert_eq!(d.live(|l| l.invoke_add_rule(1, 0, "shop.example".into())), "shop.example", "not twice");
    for none in [-1, 9999, i32::MIN] {
        assert_eq!(d.live(|l| l.invoke_add_rule(0, none, "a.exe".into())), "a.exe");
    }
});

// ---- Websites, private windows and AI apps ----

scenario!(websites_are_saved_only_after_a_yes_and_offered_for_deletion, closed |d| {
    seed(d, &[("web", 0, 20, Some("shop.example")), ("web", 20, 10, Some(""))]);
    d.open();
    look(d);
    d.live(|l| l.invoke_set_save_sites(true));
    assert_eq!(d.question(), "Save visited websites?");
    d.answer(0);
    assert!(!d.kept().usage.sites);
    d.live(|l| l.invoke_set_ai_sites(true));
    assert!(!d.kept().usage.ai.sites, "nothing to share");
    d.live(|l| l.invoke_set_save_sites(true));
    d.answer(1);
    d.live(|l| l.invoke_set_ai_sites(true));
    let u = d.kept().usage;
    assert!(u.sites && u.ai.sites && !u.private);
    d.live(|l| l.invoke_set_save_sites(false));
    let u = d.kept().usage;
    assert!(!u.sites && !u.ai.sites, "it is not shared silently next time");
    d.until("it offers to delete", || !d.question().is_empty());
    assert_eq!((d.question().as_str(), d.live(|l| l.get_question_second())), ("Delete saved websites?", "Keep".into()));
    d.answer(1);
    d.until("they are gone", || d.app().tracking.known.sites.borrow().is_empty());
    d.until("the time of the browser stays", || total(d) == "30 min");
    let left = Db::open(&data(d)).unwrap().rows("SELECT * FROM detail", &[], |_| ()).map(|r| r.len());
    assert_eq!(left.ok(), Some(1), "the private time was not meant");
});

scenario!(turned_on_again_before_the_offer_came, closed |d| {
    seed(d, &[("web", 0, 20, Some(""))]);
    d.prepare(|s| s.usage.private = true);
    d.open();
    look(d);
    d.live(|l| l.invoke_set_save_private(false));
    d.live(|l| l.invoke_set_save_private(true));
    d.answer(1);
    std::thread::sleep(Duration::from_millis(300));
    d.run(SECOND);
    assert_eq!((d.question(), d.kept().usage.private), (String::new(), true));
});

scenario!(browsers_can_reach_countlet_only_while_it_is_wanted, |d| {
    d.use_real_clock();
    let link = d.local().join("Browser\\chromium.json");
    d.open_settings();
    d.live(|l| l.invoke_set_usage(true));
    assert!(!link.exists());
    d.live(|l| l.invoke_set_save_sites(true));
    d.answer(1);
    let told: serde_json::Value = serde_json::from_slice(&fs::read(&link).unwrap()).unwrap();
    assert_eq!(told["path"], std::env::current_exe().unwrap().display().to_string());
    d.live(|l| l.invoke_look_for_browsers());
    let extension = d.local().join("Browser\\Extension");
    let manifest: serde_json::Value = serde_json::from_slice(&fs::read(extension.join("manifest.json")).unwrap()).unwrap();
    assert!(manifest["version"].is_string());
    d.news(News::Usage(Report::Browsers(["chrome.exe", "msedge.exe"].map(|e| Connected { exe: e.into(), private: None, ..Default::default() }).into())));
    assert!(d.live(|l| l.get_browsers()).contains(", "));
    d.live(|l| l.invoke_copy(1));
    assert_eq!(d.win.clipboard.take(), Some(extension.display().to_string()));
    d.live(|l| l.invoke_open_extension_folder(false));
    assert_eq!(d.win.opened.take(), [extension.display().to_string()]);
    // Firefox refuses the one for Chrome, so it has its own.
    let own = d.local().join("Browser\\Firefox extension");
    d.live(|l| l.invoke_copy(4));
    let file = d.win.clipboard.take().unwrap();
    assert_eq!(file, own.join("manifest.json").display().to_string());
    let manifest: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    assert!(manifest["background"]["scripts"].is_array() && manifest["background"]["service_worker"].is_null());
    d.live(|l| l.invoke_open_extension_folder(true));
    assert_eq!(d.win.opened.take(), [own.display().to_string()]);
    d.live(|l| l.invoke_set_usage(false));
    assert_eq!(d.live(|l| l.get_browsers()), "", "nobody listens to them now");
    assert!(link.exists(), "the window of the extension can turn it on again");
    d.live(|l| l.invoke_set_save_sites(false));
    d.answer(0);
    assert!(!link.exists());
});

scenario!(ai_apps_are_allowed_only_after_a_yes, |d| {
    d.open_settings();
    d.live(|l| l.invoke_set_ai(true));
    d.answer(0);
    assert!(!d.kept().usage.ai.on);
    d.live(|l| l.invoke_set_ai(true));
    d.answer(1);
    assert!(d.kept().usage.ai.on);
    d.live(|l| l.invoke_look_at_ai());
    assert_eq!(d.live(|l| l.get_ai_read()), "No AI app has read your usage yet");
    d.live(|l| l.invoke_copy(2));
    let setup: serde_json::Value = serde_json::from_str(&d.win.clipboard.take().unwrap()).unwrap();
    assert!(setup.to_string().contains("--mcp"), "{setup}");
    d.live(|l| l.invoke_copy(77));
    assert_eq!(d.win.clipboard.take(), None);
    d.live(|l| l.invoke_set_ai(false));
    assert!(!d.kept().usage.ai.on);
});

// ---- Keeping and deleting ----

scenario!(keeping_less_is_asked_about_and_keeping_more_is_not, closed |d| {
    seed(d, &[("old", -40 * 1440, 60, None), ("new", 5, 60, None)]);
    d.open();
    look(d);
    d.live(|l| l.invoke_set_keep(0, 1, 0));
    assert_eq!(d.question(), "Delete older data now?");
    d.answer(0);
    let before = d.kept().usage.keep;
    d.live(|l| l.invoke_set_keep(0, 0, i32::MAX));
    d.answer(1);
    assert_ne!(d.kept().usage.keep, before);
    d.live(|l| l.invoke_set_keep(0, 0, 1));
    d.answer(1);
    d.until("the old one is gone", || d.app().tracking.known.apps.borrow().iter().all(|r| r.app.exe != "old.exe") || {
        d.live(|l| l.invoke_list_apps());
        false
    });
    d.live(|l| l.invoke_keep_forever(true));
    assert_eq!((d.kept().usage.keep, d.question()), (Keep::Forever, String::new()));
    d.live(|l| l.invoke_set_keep(-5, 0, 0));
    d.answer(1);
    assert_eq!(d.kept().usage.keep, Keep::Age { years: 0, months: 0, days: 1 });
});

scenario!(everything_is_deleted_or_it_says_that_it_could_not, closed |d| {
    seed(d, &[("a", 0, 60, Some("shop.example"))]);
    d.open();
    look(d);
    let held = Db::open(&data(d)).unwrap();
    held.run("BEGIN IMMEDIATE", &[]).unwrap();
    d.live(|l| l.invoke_delete_usage());
    d.answer(1);
    d.until("it says so", || d.said() == "Couldn't delete the usage data");
    held.run("ROLLBACK", &[]).unwrap();
    drop(held);
    d.live(|l| l.invoke_delete_usage());
    d.answer(1);
    d.until("nothing is left", || is_empty(d));
    for f in fs::read_dir(d.local()).unwrap().flatten().filter(|f| f.path().is_file()) {
        let bytes = fs::read(f.path()).unwrap();
        assert!(!bytes.windows(12).any(|w| w == b"shop.example"), "{:?}", f.path());
    }
});

// ---- Data that cannot be read ----

scenario!(a_damaged_database_is_set_aside_and_recording_goes_on, closed |d| {
    seed(d, &[("a", 0, 60, None)]);
    fs::write(data(d), [b"SQLite format 3\0".as_slice(), &[0xAB; 9000]].concat()).unwrap();
    d.prepare(|s| s.usage.on = true);
    d.open();
    d.run(5 * SECOND);
    d.open_settings();
    d.live(|l| l.invoke_look_at_rings());
    d.until("a new one is there", || fs::read(data(d)).is_ok_and(|b| b.len() > 100 && b[100] != 0xAB));
    d.run(5 * SECOND);
    assert_eq!(d.card_name(), countlet_core::health::Problem::UsageDamaged.title());
    d.answer_card(false);
    assert_eq!(d.live(|l| l.get_usage_trouble()), "");
    let aside = fs::read_dir(d.local()).unwrap().flatten().any(|f| f.file_name().to_string_lossy().contains("damaged"));
    assert!(aside);
});

scenario!(a_database_of_a_later_version_is_left_alone, closed |d| {
    seed(d, &[("a", 0, 60, None)]);
    Db::open(&data(d)).unwrap().run("PRAGMA user_version = 99", &[]).unwrap();
    d.prepare(|s| s.usage.on = true);
    d.open();
    d.run(5 * SECOND);
    d.open_settings();
    d.live(|l| l.invoke_look_at_rings());
    d.until("it says so", || d.live(|l| l.get_usage_trouble()).contains("newer version"));
    assert_eq!(d.live(|l| l.get_usage_empty()), "Couldn't load your usage");
    d.close();
    assert_eq!(Db::open(&data(d)).unwrap().number("SELECT COUNT(*) FROM focus", &[]).unwrap(), Some(1));
});

scenario!(answers_that_come_late_find_nobody, closed |d| {
    seed(d, &[("a", 0, 60, None)]);
    d.open();
    for _ in 0..5 {
        look(d);
        d.live(|l| l.invoke_choose_report_week(true));
        d.live(|l| l.invoke_choose_report_week(false));
        d.live(|l| l.invoke_look_at_nights());
        d.close_settings();
    }
    d.live_free_reports();
    d.close();
    d.open();
    look(d);
    assert_eq!(total(d), "1 h 0 min");
});

impl Desk {
    /// Reports that fit nothing on the screen.
    fn live_free_reports(&self) {
        let none: Vec<AppRow> = Vec::new();
        let all = [Report::Apps(none), Report::Spent(vec![1; 90]), Report::Nights(Vec::new()), Report::PillOver, Report::Covers(Vec::new())];
        all.into_iter().for_each(|r| self.news(News::Usage(r)));
    }
}

scenario!(the_tray_icon_tells_the_day_when_the_mouse_points_at_it, |d| {
    const OFF: &str = "Tracking off";
    let tip = || d.win.tip.borrow().clone();
    assert_eq!(tip(), OFF);
    d.app().timing.start_or_pause();
    d.settle();
    assert_eq!(tip(), OFF, "nobody looks");
    d.news(News::TrayPointed);
    assert!(tip().starts_with("Tracking off\nNext: timer ends in "), "{}", tip());
    seed(d, &[("editor", 0, 0, None)]);
    d.open_settings();
    d.live(|l| l.invoke_set_usage(true));
    d.until("the day is known", || {
        d.news(News::TrayPointed);
        tip().contains(" today\nNext: timer ends in ")
    });
    d.live(|l| l.invoke_set_usage(false));
    d.news(News::TrayPointed);
    d.until("it is told", || tip().starts_with("Tracking off\nNext: timer ends in "));
    d.live(|l| l.invoke_freeze(2));
    d.news(News::TrayPointed);
    assert_eq!(tip(), "Frozen until restart");
});
