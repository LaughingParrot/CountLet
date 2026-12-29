use super::*;
use crate::{browser::Shown, clicks::{Click, ClickAction, Column}, finding::Level};
use std::path::PathBuf;

fn file(name: &str, text: Option<&str>) -> PathBuf {
    let dir = crate::scratch::folder(&format!("test-{name}"));
    fs::create_dir_all(&dir).unwrap();
    if let Some(t) = text {
        fs::write(dir.join("settings.json"), t).unwrap();
    }
    dir.join("settings.json")
}

#[test]
fn shortcut_names_start_every_word_with_a_capital() {
    assert_eq!(Command::ALL.map(Command::name), ["Start / Pause", "Stop", "Restart", "Switch shape", "Follow active window"]);
}

#[test]
fn defaults() {
    let s = Settings::default();
    assert_eq!((s.mode, s.duration_secs, s.shape, s.theme), (Mode::Timer, 1500, Shape::Pill, Theme::System));
    assert_eq!(
        (s.alerts.of(Alert::TimeUp).sound.as_deref(), s.alert_secs, s.position),
        (Some("<soft chime>"), 2, None)
    );
    let keys = Command::ALL.map(|c| s.shortcuts[&c].map(|k| k.labels().join("+")).unwrap_or_default());
    assert_eq!(keys, ["Alt+1", "Alt+3", "Alt+2", "Alt+4", "Alt+5"]);
    assert!(Command::ALL.iter().filter_map(|c| c.default_key()).all(|k| k.is_allowed()));
}

#[test]
fn the_first_shortcuts_give_way_but_chosen_ones_stay() {
    let mut old = Settings { shortcuts: first_shortcuts(), ..Default::default() };
    let path = file("first-keys", None);
    old.save(&path).unwrap();
    assert_eq!(Settings::load(&path).0.shortcuts, Settings::default().shortcuts);
    old.shortcuts.insert(Command::Follow, None);
    old.save(&path).unwrap();
    assert_eq!(Settings::load(&path).0.shortcuts, old.shortcuts);
}

#[test]
fn round_trip() {
    let path = file("round", None).with_file_name("new-folder").join("settings.json");
    let mut s = Settings {
        mode: Mode::Stopwatch,
        duration_secs: 90,
        position: Some((-5, 7)),
        ..Default::default()
    };
    s.alerts.of_mut(Alert::TimeUp).sound = None;
    s.shortcuts.insert(Command::Stop, None);
    s.clicks.all.set(Click::Ctrl, Column::Ready, ClickAction::SwitchShape);
    s.save(&path).unwrap();
    s.save(&path).unwrap();
    assert_eq!(Settings::load(&path), (s, false));
}

#[test]
fn health_starts_off_and_is_repaired() {
    let of = |json: &str| Settings::load(&file("health", Some(json))).0;
    let h = of("{}").health;
    assert!(!h.on && !h.sleep.on && !h.break_on && !h.regular_on && h.quiet_in_full && h.quiet_in_calls);
    assert!(!of(r#"{"health":{"on":true,"sleep":{"on":true}}}"#).health.is_active(), "it needs usage tracking");
    let h = of(
        r#"{"usage":{"on":true},"health":{"on":true,"regular_secs":0,"break_mins":0,"quiet_apps":"Game.exe",
        "limits":[{"site":false,"name":" A.exe","title":"A","mins":0},{"site":false,"name":"a.EXE","title":"A","mins":60},
        {"site":true,"name":"","title":"","mins":5}],"sleep":{"on":true,"bed":5000,"wake":1}}}"#,
    )
    .health;
    assert_eq!((h.on, h.regular_secs, h.break_mins, h.limits.len()), (true, 5, 1, 1));
    assert_eq!((h.limits[0].name.as_str(), h.limits[0].mins), ("a.exe", 60));
    assert_eq!((h.sleep.bed, h.sleep.wake), (1410, 420));
    assert!(h.quiet_apps.matches("game.exe"));
}

#[test]
fn each_alert_has_one_switch() {
    for a in Alert::ALL {
        let mut s = Settings::default();
        for on in [true, false, true] {
            s.turn_alert(a, on);
            assert_eq!(s.has_alert(a), on, "{a:?}");
        }
    }
    let mut s = Settings::default();
    s.turn_alert(Alert::Break, true);
    s.turn_alert(Alert::Failure, false);
    assert!(s.health.break_on && !s.diagnostics.notify, "the same as on their pages");
    s.health.sleep.before = true;
    assert!(s.has_alert(Alert::Bedtime));
    s.turn_alert(Alert::Bedtime, false);
    assert!(!s.health.sleep.before && !s.health.sleep.notify);
}

#[test]
fn frozen_means_that_nothing_is_watched_for_the_longer_time() {
    let mut s = Settings { frozen_until: Some(Pause::Until(100)), ..Default::default() };
    s.usage.on = true;
    let runs = |s: &Settings, at| s.to_watch(at).0.runs_at(at);
    assert!(!runs(&s, 99) && runs(&s, 100) && s.usage.runs_at(99), "the settings themselves stay as they are");
    s.usage.paused_until = Some(500);
    assert!(!runs(&s, 99) && !runs(&s, 499) && runs(&s, 500));
    let h = s.to_watch(0).1;
    assert_eq!((h.passes, h.no_limit_notices), ([Alert::TimeUp, Alert::Interval].into(), false));
    s.turn_alert(Alert::Limit, false);
    assert!(s.to_watch(0).1.no_limit_notices);
}

#[test]
fn reminders_can_go_without_names() {
    let mut s = Settings::default();
    let limit = |site, name: &str| Limit { site, name: name.into(), title: "Secret".into(), mins: 30, ..Default::default() };
    s.health.limits = vec![limit(false, "a.exe"), limit(true, "a.org")];
    s.privacy.hide_names = true;
    let told = s.to_watch(0).1.limits;
    assert_eq!(told.iter().map(|l| l.title.as_str()).collect::<Vec<_>>(), ["this app", "this website"]);
    assert_eq!((at_start(&told[0].title), at_start("eBay")), ("This app", "eBay"));
    assert!(s.health.limits.iter().all(|l| l.title == "Secret"), "the settings themselves stay as they are");
    s.privacy.hide_names = false;
    assert_eq!(s.to_watch(0).1.limits[0].title, "Secret");
}

#[test]
fn restart_ends_only_what_waits_for_it() {
    let with = |p| {
        let mut s = Settings { frozen_until: Some(p), ..Default::default() };
        s.health.pause(Some(p));
        s
    };
    let both = |s: &Settings| (s.frozen_until, s.health.paused_until);
    let until = Some(Pause::Until(100));
    let (mut a, mut b) = (with(Pause::Restart), with(Pause::Until(100)));
    a.forget_ended(i64::MAX - 1);
    assert_eq!((both(&a), a.next_end(0), b.next_end(0)), ((Some(Pause::Restart), Some(Pause::Restart)), None, Some(100)));
    a.restarted();
    b.restarted();
    assert_eq!((both(&a), both(&b)), ((None, None), (until, until)));
    // An update closes CountLet and opens it again.
    let mut c = with(Pause::Restart);
    c.updates.installing = Some("9.9.9".into());
    c.restarted();
    assert!(c.is_frozen(5) && c.health.is_paused(5));
}

#[test]
fn do_not_disturb_takes_tracking_along_only_if_wanted() {
    let mut s = Settings::default();
    assert_eq!(s.tracks(0), Tracks::Off(None));
    s.usage.on = true;
    s.health.pause(Some(Pause::Until(100)));
    assert_eq!(s.tracks(0), Tracks::On, "tracking goes on by default");
    s.health.stops_tracking = true;
    assert_eq!((s.tracks(0), s.tracks(100)), (Tracks::Off(Some(Pause::Until(100))), Tracks::On));
    assert!(!s.to_watch(0).0.runs_at(0) && s.to_watch(100).0.runs_at(100));
    s.health.tracks_anyway = true;
    assert!(s.to_watch(0).0.runs_at(0) && s.health.is_paused(0));
    s.health.pause(Some(Pause::Restart));
    assert_eq!(s.tracks(i64::MAX - 1), Tracks::Off(Some(Pause::Restart)));
    // Places alone never do that.
    s.health.pause(None);
    assert_eq!((s.health.quiet(0), s.tracks(0)), (Quiet::Places, Tracks::On));
}

#[test]
fn without_tracking_nothing_reminds_but_the_choice_stays() {
    let mut s = Settings::default();
    (s.health.on, s.health.sleep.on) = (true, true);
    let h = s.to_watch(0).1;
    assert!(!h.is_active() && !s.reminds() && !s.sleeps() && s.health.on);
    s.usage.on = true;
    assert!(s.to_watch(0).1.is_active() && s.reminds() && s.sleeps());
}

#[test]
fn everywhere_goes_back_to_what_was_before() {
    for (on, before) in [(true, Quiet::Places), (false, Quiet::Off)] {
        let mut h = HealthSettings { quiet_on: on, ..Default::default() };
        h.pause(Some(Pause::Until(100)));
        assert_eq!((h.quiet(99), h.quiet(100), h.waits_for_calls()), (Quiet::Everywhere, before, on));
    }
}

#[test]
fn gray_from_bedtime_to_wake_time() {
    let at = |h: u32, m: u32| (h * 60 + m) * 60;
    let mut s = SleepSettings { on: true, gray: true, bed: 23 * 60 + 30, wake: 7 * 60, ..Default::default() };
    assert_eq!(s.gray_at(at(23, 29)), Some((false, 60)));
    assert_eq!(s.gray_at(at(23, 30)), Some((true, at(7, 30))));
    assert_eq!(s.gray_at(at(6, 59)), Some((true, 60)));
    assert_eq!(s.gray_at(at(7, 0)), Some((false, at(16, 30))));
    s.gray_early = true;
    assert_eq!((s.gray_at(at(22, 59)), s.gray_at(at(23, 0))), (Some((false, 60)), Some((true, at(8, 0)))));
    // A schedule after midnight, and one that leaves almost no day.
    let late = SleepSettings { bed: 60, wake: 9 * 60, gray_early: false, ..s };
    assert_eq!((late.gray_at(at(0, 59)), late.gray_at(at(1, 0))), (Some((false, 60)), Some((true, at(8, 0)))));
    let all = SleepSettings { bed: 7 * 60 + 1, ..s };
    assert!(all.gray_at(at(7, 0)).is_some_and(|(_, next)| next > 0));
    assert_eq!(SleepSettings { gray: false, ..s }.gray_at(0), None);
    assert_eq!(SleepSettings { on: false, ..s }.gray_at(0), None);
}

#[test]
fn the_stopwatch_alerts_every_minute_at_first() {
    assert_eq!(Settings::load(&file("no-interval", Some("{}"))).0.stopwatch_every_secs, 60);
}

#[test]
fn snapping_starts_on_and_keeps_only_possible_places() {
    let of = |json: &str| Settings::load(&file("snap", Some(json))).0;
    assert_eq!(of("{}").snap, SnapSettings::default());
    assert_eq!(of(r#"{"snap":{"title_bar":false}}"#).snap.place, Place::Free);
    assert_eq!(of(r#"{"snap":{"title_bar":false,"place":"Taskbar"}}"#).snap.place, Place::Taskbar);
    assert_eq!(of(r#"{"snap":{"taskbar":false,"place":"Taskbar"}}"#).snap.place, Place::Free);
    assert_eq!(of(r#"{"snap":{"taskbar_at":[-1900,1060]}}"#).snap.taskbar_at, Some((-1900, 1060)));
    for far in ["[2000000,5]", "[5,-2147483648]", "[-2147483648,5]"] {
        assert_eq!(of(&format!(r#"{{"snap":{{"taskbar_at":{far}}}}}"#)).snap.taskbar_at, None);
    }
    let s = of(r#"{"snap":{"spots":{"a.exe":5,"b.exe":-1,"":7,"c.exe":2000000}},"away":{"spots":{"a.exe":[1,-2],"b.exe":[1,2]}}}"#);
    assert_eq!(s.snap.spots.into_iter().collect::<Vec<_>>(), [("a.exe".to_string(), 5)]);
    assert_eq!(s.away.spots.into_iter().collect::<Vec<_>>(), [("b.exe".to_string(), (1, 2))]);
}

#[test]
fn spots_ignore_capitals_and_never_grow_without_end() {
    let mut s = SnapSettings::default();
    s.remember("Code.EXE", 3);
    assert_eq!((s.spot("code.exe"), s.spot("other.exe")), (Some(3), None));
    let mut a = AwaySettings::default();
    for i in 0..500 {
        s.remember(&format!("{i:03}.exe"), i);
        a.remember(&format!("{i:03}.exe"), (i, i));
    }
    assert_eq!((s.spots.len(), a.spots.len()), (200, 200));
    assert_eq!((s.spot("499.exe"), a.spot("499.EXE")), (Some(499), Some((499, 499))));
}

#[test]
fn tracking_is_off_at_first() {
    for json in ["{}", r#"{"duration_secs":60,"alert_secs":2}"#, r#"{"usage":{"files":true}}"#] {
        let u = Settings::load(&file("usage", Some(json))).0.usage;
        assert_eq!(
            (u.on, u.paused_until, u.away_mins, u.keep, u.hidden_apps.count()),
            (false, None, 5, Keep::Age { years: 1, months: 0, days: 0 }, 0)
        );
    }
}

#[test]
fn an_ai_reads_only_what_the_user_shares() {
    let site = Shown::Site("a.org".into());
    let mut u = UsageSettings { sites: true, private: true, ..Default::default() };
    assert!(!u.ai.on && !u.shares(&site) && !u.shares(&Shown::Private), "nothing at first");
    u.ai.sites = true;
    assert!(!u.shares(&site), "the main switch is off");
    u.ai.on = true;
    assert!(u.shares(&site) && !u.shares(&Shown::Private));
    u.hidden_sites.add("a.org");
    assert!(!u.shares(&site));
    let json = r#"{"usage":{"sites":false,"private":true,"ai":{"on":true,"sites":true,"private":true}}}"#;
    let path = file("usage-ai", Some(json));
    let ai = Settings::peek(&path).usage.ai;
    assert_eq!((ai.on, ai.sites, ai.private), (true, false, true));
    let bad = file("usage-ai-bad", Some("{\"usage\":{\"ai\":{\"on\":tru"));
    assert!(!Settings::peek(&bad).usage.ai.on && bad.exists(), "a damaged file is only looked at");
}

#[test]
fn what_a_browser_shows_is_saved_only_with_consent() {
    let mut u = UsageSettings::default();
    let site = |n: &str| Shown::Site(n.into());
    assert!(!u.records(&site("a.org")) && !u.records(&Shown::Private) && !u.needs_browsers());
    u.sites = true;
    u.hidden_sites.add("bank.com");
    assert!(u.records(&site("a.org")) && !u.records(&site("bank.com")) && !u.records(&Shown::Private));
    assert!(!u.records(&site("online.bank.com")) && u.records(&site("mybank.com")) && u.records(&site("com")));
    assert!(!u.needs_browsers(), "tracking itself is off");
    u.on = true;
    assert!(u.needs_browsers());
    let json = r#"{"usage":{"excepted_sites":["WWW.Bank.com","http://x/y"," "]}}"#;
    let u = Settings::load(&file("usage-sites", Some(json))).0.usage;
    assert_eq!(u.hidden_sites.text(), "bank.com\n");
}

#[test]
fn limits_for_usage() {
    let of = |json: &str| Settings::load(&file("usage-limits", Some(json))).0.usage;
    let u = of(r#"{"usage":{"away_mins":0,"keep":{"For":[0,"Days"]},"excepted":["Discord.EXE"," "]}}"#);
    assert_eq!((u.away_mins, u.keep), (1, Keep::Age { years: 0, months: 0, days: 1 }));
    assert!(u.is_excepted("discord.exe") && u.hidden_apps.count() == 1);
    let u = of(r#"{"usage":{"away_mins":200,"keep":{"For":[5000,"Years"]}}}"#);
    assert_eq!((u.away_mins, u.keep), (60, Keep::Age { years: 99, months: 0, days: 0 }));
    assert_eq!(of(r#"{"usage":{"keep":"Forever"}}"#).keep, Keep::Forever);
}

#[test]
fn exclusion_rules_are_saved_as_written() {
    let old = r#"{"usage":{"excepted":["!odd.exe","b.exe"],"hidden_apps":"! mine\n*game*\n/(broken/"}}"#;
    let path = file("usage-rules", Some(old));
    let s = Settings::load(&path).0;
    assert_eq!(s.usage.hidden_apps.text(), "! mine\n*game*\n/(broken/\n/^!odd\\.exe$/\nb.exe\n");
    assert!(s.usage.is_excepted("!ODD.exe") && s.usage.is_excepted("b.exe") && s.usage.is_excepted("gamebar.exe"));
    s.save(&path).unwrap();
    assert!(!fs::read_to_string(&path).unwrap().contains("excepted"), "earlier lists are gone");
    assert_eq!(Settings::load(&path).0, s);
    assert_eq!(Settings::peek(&path).usage, s.usage);
}

#[test]
fn a_pause_ends_by_itself() {
    let mut u = UsageSettings { on: true, paused_until: Some(1000), ..Default::default() };
    assert_eq!([u.runs_at(999), u.runs_at(1000)], [false, true]);
    u.on = false;
    assert!(!u.runs_at(1000));
}

#[test]
fn keeping_time() {
    use Unit::*;
    let texts = [(1, Years), (2, Years), (1, Days), (11, Months)].map(|(n, u)| Keep::For(n, u).text());
    assert_eq!(texts, ["1 year", "2 years", "1 day", "11 months"]);
    assert_eq!(Keep::Forever.text(), "forever");
    assert_eq!(Keep::Age { years: 1, months: 2, days: 1 }.text(), "1 year, 2 months, 1 day");
    // The number of one unit becomes the same time in boxes.
    for (n, unit, want) in [(400, Days, (1, 1, 5)), (99, Days, (0, 0, 99)), (14, Months, (0, 14, 0)), (120, Months, (9, 10, 15)), (2, Years, (2, 0, 0))] {
        let (years, months, days) = want;
        let (old, new) = (Keep::For(n, unit), Keep::Age { years, months, days });
        assert_eq!((old.repaired(), new.days(), new.repaired()), (new, old.days(), new));
    }
    assert_eq!(Keep::Age { years: 0, months: 0, days: 0 }.repaired().text(), "1 day");
    assert_eq!([Keep::For(2, Months).days(), Keep::Forever.days()], [Some(60), None]);
    assert!(Keep::For(11, Months).is_shorter_than(Keep::For(1, Years)));
    assert!(Keep::For(999, Years).is_shorter_than(Keep::Forever));
    assert!(!Keep::For(1, Years).is_shorter_than(Keep::For(365, Days)));
    assert!(!Keep::Forever.is_shorter_than(Keep::Forever));
}

#[test]
fn missing_and_old_files() {
    assert_eq!(Settings::load(&file("missing", None)), (Settings::default(), false));
    let (s, damaged) = Settings::load(&file("old", Some(r#"{"duration_secs":60,"shortcuts":{"Stop":null}}"#)));
    assert!(!damaged);
    assert_eq!(s.duration_secs, 60);
    assert_eq!(s.shortcuts[&Command::Stop], None);
    assert_eq!(s.shortcuts[&Command::Restart], Settings::default().shortcuts[&Command::Restart]);
}

#[test]
fn damaged_file() {
    let path = file("damaged", Some("{oops"));
    assert_eq!(Settings::load(&path), (Settings::default(), false));
    assert!(!path.exists());
    assert_eq!(fs::read_to_string(path.with_file_name("settings.damaged.json")).unwrap(), "{oops");
}

#[test]
fn a_file_that_is_not_text_is_set_aside() {
    let path = file("not-text", Some(""));
    fs::write(&path, b"{\xff\xfe").unwrap();
    assert_eq!(Settings::load(&path), (Settings::default(), false));
    assert_eq!(fs::read(path.with_file_name("settings.damaged.json")).unwrap(), b"{\xff\xfe");
}

#[cfg(windows)]
#[test]
fn a_file_in_use_is_never_lost() {
    use std::os::windows::fs::OpenOptionsExt;
    let path = file("in-use", Some(r#"{"duration_secs":60}"#));
    let lock = |p: &Path| fs::OpenOptions::new().read(true).share_mode(0).open(p).unwrap();

    // Free again after a moment: read as usual.
    let held = lock(&path);
    let free = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(150));
        drop(held);
    });
    let (s, in_the_way) = Settings::load(&path);
    free.join().unwrap();
    assert_eq!((s.duration_secs, in_the_way), (60, false));

    // Never free: the caller learns that the file must be set aside before saving.
    let held = lock(&path);
    assert_eq!(Settings::load(&path), (Settings::default(), true));
    assert!(set_aside(&path).is_err());
    drop(held);
    set_aside(&path).unwrap();
    assert!(fs::read_to_string(path.with_file_name("settings.damaged.json")).unwrap().contains("60"));
}

#[test]
fn limits() {
    for (json, secs, alert) in [
        (r#"{"duration_secs":0,"alert_secs":0,"stopwatch_every_secs":0}"#, 1, 1),
        (r#"{"duration_secs":400000,"alert_secs":99}"#, 359_999, 30),
    ] {
        let (s, _) = Settings::load(&file("limits", Some(json)));
        assert_eq!((s.duration_secs, s.alert_secs), (secs, alert));
        assert!((1..=MAX_DURATION_SECS).contains(&s.stopwatch_every_secs));
    }
}

#[test]
fn impossible_places_in_the_file_are_limited() {
    let json = r#"{"position":[2147483647,-2147483648]}"#;
    let (s, _) = Settings::load(&file("far", Some(json)));
    assert_eq!(s.position, Some((100_000, -100_000)));
    let (s, _) = Settings::load(&file("near", Some(r#"{"position":[-1280,40]}"#)));
    assert_eq!(s.position, Some((-1280, 40)));
}

#[test]
fn the_users_own_sound_always_has_a_name() {
    let own = |json: &str| Settings::load(&file("own", Some(json))).0.alerts.of(Alert::TimeUp).clone();
    let l = own(r#"{"alert_sound":"<own>","own_sound":"Bell.mp3"}"#);
    assert_eq!((l.sound.as_deref(), l.own.as_deref()), (Some(OWN_SOUND), Some("Bell.mp3")));
    assert_eq!(own(r#"{"alert_sound":"<own>"}"#).own.as_deref(), Some("Your sound"));
    assert_eq!(own(r#"{"alert_sound":"tada.wav"}"#).own, None);
    // Older files know nothing about it.
    assert_eq!(own("{}").own, None);
}

/// No file, however broken, may stop CountLet from starting or give values it cannot use.
#[test]
fn a_thousand_broken_files_load_safely() {
    let good = serde_json::to_string(&Settings { position: Some((5, 5)), ..Default::default() }).unwrap();
    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next = |n: usize| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x % n as u64) as usize
    };
    for round in 0..1000 {
        let mut bytes = good.clone().into_bytes();
        for _ in 0..=next(4) {
            let at = next(bytes.len());
            match round % 4 {
                0 => bytes[at] = next(256) as u8,
                1 => bytes.truncate(at.max(1)),
                2 => bytes.insert(at, b"-9{}[],\":"[next(9)]),
                _ => {
                    bytes.remove(at);
                }
            }
        }
        let s = Settings::parse(&bytes).unwrap_or_default();
        let text = String::from_utf8_lossy(&bytes);
        assert!((1..=MAX_DURATION_SECS).contains(&s.duration_secs), "{text}");
        assert!((1..=MAX_ALERT_SECS).contains(&s.alert_secs), "{text}");
        assert!(s.position.is_none_or(|(x, y)| x.abs() <= MAX_PLACE && y.abs() <= MAX_PLACE), "{text}");
        assert!((1..=MAX_AWAY_MINS).contains(&s.usage.away_mins), "{text}");
        assert!(s.usage.keep == s.usage.keep.repaired(), "{text}");
        assert_eq!(s.shortcuts.len(), Command::ALL.len(), "{text}");
        assert!(s.shortcuts.values().flatten().all(Hotkey::is_allowed), "{text}");
    }
}

#[test]
fn unusable_shortcuts_in_the_file_are_replaced() {
    let key =
        |ctrl, shift, key| format!(r#"{{"ctrl":{ctrl},"alt":false,"shift":{shift},"win":false,"key":{key}}}"#);
    // A plain letter, Shift with a letter, and a lock key would each spoil normal typing.
    for bad in [key(false, false, 0x41), key(false, true, 0x41), key(true, false, 0x14), key(true, false, 0)] {
        let json = format!(r#"{{"shortcuts":{{"Stop":{bad}}}}}"#);
        let (s, _) = Settings::load(&file("bad-key", Some(&json)));
        assert_eq!(s.shortcuts, Settings::default().shortcuts, "{bad}");
    }
    // The same shortcut twice: the first keeps it.
    let good = key(true, false, 0x41);
    let json = format!(r#"{{"shortcuts":{{"StartPause":{good},"Stop":{good}}}}}"#);
    let (s, _) = Settings::load(&file("twice", Some(&json)));
    assert!(s.shortcuts[&Command::StartPause].is_some());
    assert_eq!(s.shortcuts[&Command::Stop], None);
}

#[test]
fn parts() {
    for ((h, m, s), want) in [
        ((0, 0, 0), 1),
        ((0, 25, 0), 1500),
        ((99, 59, 59), 359_999),
        ((0, 90, 0), 5400),
        ((4_000_000, 0, 0), 359_999),
    ] {
        assert_eq!(duration_from_parts(h, m, s), want);
    }
}

#[test]
fn recording_a_shortcut() {
    let key = |ctrl, key| Hotkey { ctrl, alt: false, shift: false, win: false, key };
    let try_it = Recorded::of;
    for held in [0x10, 0x11, 0x12, 0x5B, 0x5C] {
        assert_eq!(try_it(key(true, held)), Recorded::Waiting);
    }
    assert_eq!(try_it(key(false, 0x1B)), Recorded::Cancel);
    assert_eq!(try_it(key(false, 0x08)), Recorded::Clear);
    assert_eq!(try_it(key(false, 0x41)), Recorded::Refuse("Add Ctrl, Alt or Win".into()));
    assert_eq!(try_it(key(true, 0x14)), Recorded::Refuse("This key can't be used".into()));
    assert_eq!(try_it(key(true, 0x41)), Recorded::Accept(key(true, 0x41)));
    let own = Command::StartPause.default_key().unwrap();
    assert_eq!(try_it(own), Recorded::Accept(own));
}

#[test]
fn the_size_and_the_snapped_look() {
    let of = |json: &str| Settings::parse(json.as_bytes()).unwrap();
    assert_eq!((of("{}").size, of("{}").snapped_look), (100, SnappedLook::Battery));
    assert_eq!([r#"{"size":10}"#, r#"{"size":250}"#, r#"{"size":130}"#].map(|j| of(j).size), [75, 200, 130]);
}

#[test]
fn the_ground_of_ticklet() {
    let of = |json: &str| Settings::parse(json.as_bytes()).unwrap().ground;
    assert_eq!(of("{}"), Ground::Theme);
    let own = Settings { ground: Ground::Colour([1, 200, 3]), ..Default::default() };
    assert_eq!(of(&serde_json::to_string(&own).unwrap()), own.ground);
    assert_eq!([true, false].map(|dark| Ground::Theme.colour(dark)), [Ground::NEAR_BLACK, Ground::NEAR_WHITE]);
    assert_eq!([true, false].map(|dark| own.ground.colour(dark)), [[1, 200, 3]; 2]);
    let two = Settings { ground: Ground::Pair { dark: [1, 2, 3], light: [200, 201, 202] }, ..Default::default() };
    assert_eq!(of(&serde_json::to_string(&two).unwrap()), two.ground);
    assert_eq!([true, false].map(|dark| two.ground.colour(dark)), [[1, 2, 3], [200, 201, 202]]);
    // What earlier versions offered has a colour for each theme now, and the user's own stays as it was.
    let new = |c| Ground::Colour(c).for_both_themes();
    for (i, (_, dark, light)) in Ground::OFFERED.iter().enumerate() {
        assert_eq!((new(*dark).pair(), new(*dark).offered()), ((*dark, *light), Some(i)));
        let bright = |c: &[u8; 3]| u32::from(c[0]) * 299 + u32::from(c[1]) * 587 + u32::from(c[2]) * 114;
        assert!(bright(dark) < 60_000 && bright(light) > 210_000, "the time is easy to read on both");
    }
    assert_eq!((new(Ground::NEAR_WHITE).offered(), new([1, 200, 3]).pair()), (Some(0), ([1, 200, 3], [1, 200, 3])));
    assert!(own.changes_since(&Settings::default()).contains(&Deed::LookSet));
}

#[test]
fn the_same_name_in_two_folders_are_two_apps() {
    let (a, b) = (app_key(r"C:\Program Files\Browser\chrome.exe"), app_key(r"C:\Users\someone\Other\Chrome.exe"));
    assert!(a != b && a.starts_with("chrome.exe#") && !b.contains("someone"), "{a} {b}");
    assert_eq!(app_key(r"C:\Apps\tool-1.2.3\tool.exe"), app_key(r"C:\Apps\tool-1.10.0\tool.exe"), "an update");
    let mut s = SnapSettings::default();
    s.set_level(&a, Level::Hand);
    s.remember(&a, 50);
    assert_eq!((s.level(&a), s.level(&b), s.spot(&b)), (Some(Level::Hand), None, None));
    s.except(&a, true);
    assert!(s.is_excepted("chrome.exe") && s.is_excepted(&b), "a rule of the user is about the name that is seen");
    assert_eq!(s.known().len(), 1);
    s.start_again(&a);
    assert!(s.known().is_empty() && !s.is_excepted(&a));
}

#[test]
fn an_old_place_is_still_found() {
    let mut s = SnapSettings::default();
    s.spots.insert("editor.exe".into(), 70);
    let key = app_key(r"D:\Apps\Editor.exe");
    assert_eq!(s.spot(&key), Some(70));
    s.forget_spot(&key);
    assert_eq!(s.spot(&key), None);
}

#[test]
fn a_place_over_a_full_screen_app_can_be_forgotten() {
    let mut a = AwaySettings::default();
    a.remember("Film.exe", (10, 20));
    assert_eq!(a.spot("film.exe"), Some((10, 20)));
    a.forget("film.exe#1f3a9c02");
    assert_eq!(a.spot("film.exe"), None);
}

#[test]
fn nothing_is_remembered_when_it_is_off() {
    let mut s = SnapSettings::default();
    s.remember("a.exe", 5);
    s.set_level("a.exe", Level::Positions);
    s.set_remember_places(false);
    s.remember("b.exe", 5);
    assert!(s.spots.is_empty() && s.level("a.exe") == Some(Level::Positions), "choices stay, places do not");
    for i in 0..500 {
        s.set_level(&format!("{i}.exe"), Level::Ask);
    }
    assert!(s.levels.len() <= 200);
}

#[test]
fn each_app_can_have_a_choice_of_its_own() {
    let mut s = SnapSettings::default();
    let key = app_key(r"C:\Office\WINWORD.EXE");
    assert_eq!(s.choice(&key), Choice::Automatic);
    // From the list of apps, which knows only the file name.
    s.choose("WinWord.exe", Choice::Way(Level::Picture));
    assert_eq!((s.choice(&key), s.level(&key)), (Choice::Way(Level::Picture), Some(Level::Picture)));
    s.choose(&key, Choice::Way(Level::Ask));
    assert_eq!((s.choice(&key), s.levels.len()), (Choice::Way(Level::Ask), 1), "the newest one counts");
    s.remember(&key, 40);
    s.choose(&key, Choice::Off);
    assert_eq!((s.choice(&key), s.known().into_iter().collect::<Vec<_>>()), (Choice::Off, vec![key.as_str()]));
    s.except(&key, false);
    assert_eq!((s.choice(&key), s.spot(&key)), (Choice::Way(Level::Ask), Some(40)), "all of it is still there");
    s.choose(&key, Choice::Automatic);
    assert_eq!((s.choice(&key), s.level(&key)), (Choice::Automatic, None));
}
