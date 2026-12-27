//! Files that are damaged, locked, missing or from another time, and ends that nobody planned.

use super::desk::{scenario, Desk, HOUR, MINUTE, SECOND};
use crate::diag;
use countlet_core::{
    engine::Mode,
    feedback::Crash,
    settings::{Command, Keep, Settings},
};
use std::{fs, os::windows::fs::OpenOptionsExt, path::Path};

fn write(path: &Path, what: impl AsRef<[u8]>) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, what).unwrap();
}

/// Holds a file so that nobody else can read, write or replace it.
fn lock(path: &Path) -> fs::File {
    fs::OpenOptions::new().read(true).share_mode(0).open(path).unwrap()
}

/// Closes the first card, which comes some seconds after the start, and gives its name.
fn first_card(d: &Desk) -> String {
    d.run(5 * SECOND);
    let name = d.card_name();
    if !name.is_empty() {
        d.answer_card(false);
    }
    name
}

scenario!(a_new_user_gets_the_defaults_and_no_word_about_it, closed |d| {
    d.open();
    assert_eq!((d.secs(), first_card(d)), (25 * 60, String::new()));
    d.open_settings();
    d.live(|l| l.invoke_set_alert(3));
    let json = |s: &Settings| serde_json::to_value(s).unwrap();
    let (kept, usual) = (json(&d.kept()), json(&Settings::default()));
    let changed: Vec<_> = usual.as_object().unwrap().keys().filter(|k| kept[*k] != usual[*k]).cloned().collect();
    assert_eq!(changed, ["alert_secs", "fixed_edge", "position", "tour"], "and the place on this screen");
});

scenario!(damaged_settings_are_kept_beside_and_replaced, closed |d| {
    let whole = serde_json::to_string(&Settings::default()).unwrap();
    let damaged: [Vec<u8>; 7] = [
        Vec::new(),
        vec![0; 4096],
        whole[..whole.len() / 2].into(),
        b"7".into(),
        whole.replace("1500", "\"soon\"").into(),
        whole.replace("1500", "-3").into(),
        "[".repeat(100_000).into(),
    ];
    for (i, bytes) in damaged.into_iter().enumerate() {
        write(&d.settings_file(), &bytes);
        d.open();
        assert_eq!(d.secs(), 25 * 60, "case {i}");
        assert_eq!(fs::read(d.settings_file().with_file_name("settings.damaged.json")).unwrap(), bytes, "case {i}");
        assert_eq!(first_card(d), "Your settings were reset", "case {i}");
        d.close();
        assert_eq!(Settings::peek(&d.settings_file()).duration_secs, 25 * 60);
    }
});

scenario!(numbers_no_page_would_accept_are_put_right, closed |d| {
    write(&d.settings_file(), r#"{
        "duration_secs": 4294967295, "stopwatch_every_secs": 0, "alert_secs": 255, "position": [2147483647, -2147483648],
        "alert_sound": "..\\..\\secret.wav", "from_a_later_version": {"a": [1, 2]},
        "shortcuts": {"Stop": {"ctrl": false, "alt": false, "shift": false, "win": false, "key": 65}},
        "snap": {"taskbar": false, "place": "Taskbar", "spots": {"": 5, "a.exe": -9}},
        "usage": {"away_mins": 0, "keep": {"For": [0, "Days"]}, "sites": false, "ai": {"on": true, "sites": true}},
        "health": {"on": true, "break_mins": 0, "regular_secs": 0, "sleep": {"on": true, "bed": 9999, "wake": 9999}}
    }"#);
    d.open();
    d.draw();
    let r = d.app().stage.body.shape();
    assert!(r.x >= 0 && r.x + r.w <= 1920 && r.y >= 0 && r.y + r.h <= 1080, "it is on the screen: {r:?}");
    d.click((false, false));
    d.close();
    let s = Settings::peek(&d.settings_file());
    assert_eq!((s.duration_secs, s.stopwatch_every_secs, s.alert_secs), (359_999, 1, 30));
    assert_eq!((s.usage.away_mins, s.usage.keep, s.usage.ai.sites), (1, Keep::Age { years: 0, months: 0, days: 1 }, false));
    assert_eq!((s.health.on, s.health.sleep.on, s.health.break_mins, s.health.sleep.bed), (false, false, 1, 1410));
    assert_eq!(s.shortcuts[&Command::Stop], Settings::default().shortcuts[&Command::Stop]);
    assert!(s.snap.spots.is_empty());
});

scenario!(a_locked_file_is_told_and_saved_later, |d| {
    d.open_settings();
    d.live(|l| l.invoke_set_alert(4));
    d.kept();
    let held = lock(&d.settings_file());
    d.live(|l| l.invoke_set_alert(5));
    d.run(10 * SECOND);
    assert_eq!(d.card_name(), "Your settings couldn't be saved");
    d.answer_card(false);
    drop(held);
    d.live(|l| l.invoke_set_alert(6));
    assert_eq!(d.kept().alert_secs, 6);
    let log = d.log();
    assert!(log.contains("SETTINGS-SAVE") && log.trim_end().ends_with("working again") || log.matches("SETTINGS-SAVE").count() == 2, "{log}");
});

scenario!(settings_that_were_locked_at_the_start_are_not_lost, closed |d| {
    d.prepare(|s| s.duration_secs = 77);
    let held = lock(&d.settings_file());
    d.open();
    assert_eq!(d.secs(), 25 * 60);
    drop(held);
    d.click((false, false));
    d.open_settings();
    d.live(|l| l.invoke_set_alert(9));
    assert_eq!(d.kept().alert_secs, 9);
    let old = Settings::peek(&d.settings_file().with_file_name("settings.damaged.json"));
    assert_eq!(old.duration_secs, 77, "they are beside the new ones");
});

scenario!(nothing_can_be_written_and_the_timer_still_works, closed |d| {
    // Files where the folders should be.
    write(d.settings_file().parent().unwrap(), "in the way");
    write(&d.local(), "in the way");
    d.open_as_it_is();
    d.click((false, false));
    d.run(25 * 60 * SECOND);
    assert_eq!(d.win.rung.get(), 1);
    d.open_settings();
    d.live(|l| l.invoke_set_usage(true));
    d.until("it is said why nothing is recorded", || !d.live(|l| l.get_usage_trouble()).is_empty());
    d.live(|l| l.invoke_open_usage_folder());
    assert_eq!(d.said(), "Couldn't open the folder");
    d.live(|l| l.invoke_look_for_browsers());
    assert_eq!(d.said(), "Couldn't save the browser extension");
});

// ---- Ends ----

fn crash(d: &Desk, why: &str) {
    write(&d.local().join("Logs").join(diag::CRASH), Crash { version: "1.0.0".into(), at: d.win.utc(), why: why.into() }.text());
}

const CARD: &str = "CountLet closed unexpectedly";

scenario!(a_crash_is_asked_about_once_a_day, closed |d| {
    crash(d, "src/a.rs:1:2: index 7 is out of range (thread main)");
    d.open();
    assert!(d.knows_of_crash());
    d.run(5 * SECOND);
    assert_eq!(d.card_name(), CARD);
    d.answer_card(false);
    assert!(!d.local().join("Logs").join(diag::CRASH).exists() && d.app().views.settings.borrow().is_none());
    d.close();
    // The same fault with another number.
    crash(d, "src/a.rs:1:2: index 8 is out of range (thread main)");
    d.open();
    assert_eq!(first_card(d), "");
    d.close();
    crash(d, "src/b.rs:1:2: another one");
    d.open();
    assert_eq!(first_card(d), CARD, "another fault");
    d.close();
    d.win.wall.set(d.win.wall.get() + 25 * 3_600_000);
    crash(d, "src/b.rs:1:2: another one");
    d.open();
    assert_eq!(first_card(d), CARD, "a day later");
});

scenario!(the_crash_report_holds_no_private_details, closed |d| {
    let user = std::env::var("USERNAME").unwrap();
    crash(d, &format!("src/a.rs:1:2: cannot open C:\\Users\\{user}\\Documents\\taxes.xlsx for someone@example.com"));
    d.open();
    d.run(5 * SECOND);
    d.answer_card(true);
    assert_eq!((d.page(), d.live(|l| l.get_report_kind())), (crate::PageName::Help, 1));
    let (text, removed) = d.live(|l| (l.get_report_text().to_string(), l.get_report_removed().to_string()));
    for secret in [user.as_str(), "taxes", "someone@example.com"] {
        assert!(!text.to_lowercase().contains(&secret.to_lowercase()), "{text}");
    }
    assert!(text.contains("src/a.rs:1:2") && !removed.is_empty(), "{text} / {removed}");
    d.draw();
});

scenario!(an_unanswered_crash_card_leaves_the_report_in_help, closed |d| {
    crash(d, "src/a.rs:1:2: x");
    d.open();
    d.run(5 * SECOND);
    assert_eq!(d.card_name(), CARD);
    d.run(11 * 60 * SECOND);
    assert!(d.card().is_none());
    d.open_settings();
    d.live(|l| l.invoke_start_report(1));
    assert!(d.live(|l| l.get_report_text()).contains("src/a.rs:1:2"));
});

scenario!(an_end_without_a_word_counts_as_a_crash_but_a_power_cut_does_not, |d| {
    d.vanish();
    d.open();
    assert!(d.knows_of_crash());
    d.close();
    d.open();
    assert!(!d.knows_of_crash(), "this time it was closed");
    d.vanish();
    // Windows itself was started after that.
    d.win.awake.set(SECOND);
    d.win.wall.set(d.win.wall.get() + 3_600_000);
    d.open();
    assert!(!d.knows_of_crash());
    assert!(d.log().contains("not closed") || d.log().lines().count() > 3, "{}", d.log());
});

scenario!(notes_that_make_no_sense_are_no_crash, closed |d| {
    for note in ["", "\n\n\n", "1.0.0", "1.0.0\nsoon\nwhy", "../../x\n5\nwhy", "\u{0}\u{1}"] {
        write(&d.local().join("Logs").join(diag::CRASH), note);
        d.open();
        assert!(!d.knows_of_crash(), "{note:?}");
        d.close();
    }
});

scenario!(a_strange_log_does_no_harm_and_an_old_one_is_shortened, closed |d| {
    let old = "2020-01-01 10:00:00  1.0.0  opened\r\n".repeat(20_000);
    write(&d.local().join("Logs\\countlet.log"), [old.as_bytes(), &[0xFF, 0xFE, 0, b'\n'], "ünï\n".as_bytes()].concat());
    d.open();
    assert!(d.log().len() < 10_000, "{}", d.log().len());
    d.open_settings();
    d.live(|l| l.invoke_start_report(1));
    d.live(|l| l.invoke_clear_log());
    assert_eq!(d.question(), "Clear the diagnostic log?");
    d.answer(1);
    assert_eq!((d.said(), d.log()), ("Diagnostic log cleared".into(), String::new()));
});

scenario!(open_for_a_week_with_every_kind_of_interruption, |d| {
    d.app().timing.set_mode(Mode::Stopwatch);
    d.click((false, false));
    for day in 0..7 {
        d.run(MINUTE);
        d.sleep(20 * HOUR - MINUTE);
        d.open_settings();
        d.live(|l| l.invoke_choose_shape(day % 2));
        d.run(MINUTE);
        d.sleep(4 * HOUR - MINUTE);
        d.close_settings();
    }
    assert_eq!(d.secs(), 7 * 24 * 3600);
});
