//! Reminders, limits, the pause screen and the sleep schedule. When something is due is a matter of
//! `countlet_core::care`. Here it is said, and answered.

use super::desk::{scenario, Desk, HOUR, MINUTE, SECOND};
use crate::{
    usage::{store::KnownApp, AppRow, Report},
    win::{clock, hub::News, toast::Answer},
    PageName,
};
use countlet_core::{
    alerts::{Alert, Way},
    care::{Cover, Notice},
    engine::{Mode, State},
    geometry::Rect,
    settings::{HealthSettings, Limit},
};
use slint::Model;

const MIN: i64 = 60_000;

fn tell(d: &Desk, r: Report) {
    d.news(News::Usage(r));
}

fn limit(name: &str, mins: u16) -> Limit {
    Limit { site: false, name: name.into(), title: name.to_uppercase(), mins, ..Default::default() }
}

fn at_limit(name: &str) -> Notice {
    Notice::Limit { site: false, name: name.into(), title: name.to_uppercase(), spent: 60 * MIN }
}

/// Health is on, with a limit for one app.
fn with_a_limit(d: &Desk) {
    with_a_limit_said_by(d, Way::Banner);
}

/// The same, with limits and failures said in this way.
fn with_a_limit_said_by(d: &Desk, way: Way) {
    d.prepare(|s| {
        (s.usage.on, s.health.on) = (true, true);
        s.health.limits = vec![Limit { pause: true, ..limit("game.exe", 60) }];
        [Alert::Limit, Alert::Failure].into_iter().for_each(|a| s.alerts.of_mut(a).way = way);
    });
    d.use_real_clock();
    d.open();
}

/// Every reminder is on, and a break uses the timer.
fn with_reminders(d: &Desk) {
    d.prepare(|s| {
        (s.usage.on, s.health.on, s.health.break_on, s.health.rest_covers) = (true, true, true, false);
        (s.health.sleep.on, s.health.sleep.notify, s.health.sleep.before) = (true, true, true);
    });
    d.open();
}

fn game(site: bool) -> Cover {
    Cover { site, name: "game.exe".into(), title: "Game".into(), spent: 60 * MIN }
}

fn cover(d: &Desk, site: bool) {
    tell(d, Report::Covers(vec![(game(site), d.win.others().0 as isize)]));
}

fn is_free(d: &Desk) -> bool {
    d.kept().health.limits[0].is_free(clock::utc())
}

// ---- The page ----

scenario!(turning_tracking_on_brings_reminders_and_sleep_back, closed |d| {
    d.prepare(|s| (s.usage.on, s.health.on, s.health.sleep.on) = (true, true, true));
    d.open();
    d.open_settings();
    let health = |d: &Desk| d.app().saved.settings().borrow().to_watch(clock::utc()).1;
    assert!(health(d).on && health(d).sleep.on);
    d.live(|l| l.invoke_set_usage(false));
    let s = d.kept();
    assert!(s.health.on && s.health.sleep.on, "the user's choice stays");
    assert!(!health(d).on && !health(d).sleep.on && !s.reminds() && !s.sleeps(), "but nothing of it happens");
    assert_eq!(d.live(|l| (l.get_usage_on(), l.get_usage_off())), (false, "Tracking off".into()));
    d.live(|l| l.invoke_set_usage(true));
    assert!(health(d).on && health(d).sleep.on);
    d.live(|l| l.invoke_look_at_care());
    d.win.notes_blocked.set(true);
    d.live(|l| l.invoke_look_at_care());
    d.until("it is said", || d.live(|l| l.get_care_state()) == "Notifications for CountLet are turned off in Windows");
    d.live(|l| l.invoke_set_care(false));
    assert_eq!((d.kept().usage.on, d.live(|l| l.get_care_state())), (true, "Off".into()));
});

scenario!(the_times_of_the_reminders_stay_within_bounds, closed |d| {
    d.prepare(|s| (s.usage.on, s.health.on) = (true, true));
    d.open();
    d.open_settings();
    for (typed, secs) in [((0, 0, 0), 5), ((99, 99, 99), 12 * 3600), ((-1, 5, -9), 300), ((1, 2, 3), 3723)] {
        d.live(|l| l.invoke_type_regular(typed.0, typed.1, typed.2));
        d.live(|l| l.invoke_end_regular());
        assert_eq!(d.kept().health.regular_secs, secs, "{typed:?}");
    }
    // Typed, and then the window was closed.
    d.live(|l| l.invoke_type_regular(0, 7, 0));
    d.close_settings();
    assert_eq!(d.kept().health.regular_secs, 420);
    d.open_settings();
    for (typed, mins) in [((0, 0), 1), ((99, 99), 720), ((-1, 5), 5), ((1, 25), 85)] {
        d.live(|l| l.invoke_type_break(typed.0, typed.1));
        assert_eq!(d.live(|l| (l.get_break_hours(), l.get_break_minutes())), typed, "as it is typed");
        d.live(|l| l.invoke_end_break());
        assert_eq!(d.kept().health.break_mins, mins, "{typed:?}");
    }
    d.live(|l| l.invoke_type_break(0, 30));
    d.close_settings();
    d.open_settings();
    d.live(|l| l.invoke_set_break(true));
    d.live(|l| l.invoke_set_care_calls(false));
    d.live(|l| l.invoke_set_care_full(false));
    let h = d.kept().health;
    assert_eq!((h.break_mins, h.break_on, h.quiet_in_calls, h.quiet_in_full), (30, true, false, false));
    d.live(|l| l.invoke_save_care_rules(1, "a.exe".into(), "a.org".into()));
    d.live(|l| l.invoke_save_care_rules(2, "b.exe\nc*".into(), "".into()));
    d.live(|l| l.invoke_save_care_rules(2, "/(/".into(), "".into()));
    let h = d.kept().health;
    assert_eq!((h.regular_except.text(), h.quiet_apps.text()), ("a.exe", "b.exe\nc*"));
    let names = |d: &Desk| d.live(|l| l.get_quiet().iter().map(|r| r.name.to_string()).collect::<Vec<_>>());
    assert_eq!(names(d), ["b", "c*"]);
});

scenario!(reminders_pause_until_the_time_is_over, closed |d| {
    d.prepare(|s| (s.usage.on, s.health.on) = (true, true));
    d.open();
    d.open_settings();
    d.live(|l| l.invoke_pause_care(1));
    assert!(!d.live(|l| l.get_care_paused()).is_empty());
    d.run(HOUR + MINUTE);
    d.live(|l| l.invoke_look_at_care());
    assert_eq!((d.kept().health.paused_until, d.live(|l| l.get_care_paused())), (None, "".into()));
});

scenario!(do_not_disturb_brings_tracking_back, closed |d| {
    d.prepare(|s| (s.usage.on, s.health.stops_tracking) = (true, true));
    d.open();
    d.open_settings();
    let off = |d: &Desk| (d.live(|l| l.get_usage_off().to_string()), d.app().tracking.is_running());
    assert_eq!(off(d), (String::new(), true));
    d.live(|l| l.invoke_pause_care(1));
    assert_eq!(off(d), ("Tracking off until 11:00 AM".into(), false));
    d.run(HOUR + MINUTE);
    assert_eq!(off(d), (String::new(), true));
    // The user can have it back earlier, and only until the next time.
    d.live(|l| l.invoke_pause_care(2));
    assert_eq!(off(d), ("Tracking off until restart".into(), false));
    d.live(|l| l.invoke_set_usage(true));
    assert_eq!((off(d), d.live(|l| l.get_care_paused())), ((String::new(), true), "Until restart".into()));
    d.live(|l| l.invoke_pause_care(0));
    d.live(|l| l.invoke_pause_care(3));
    assert!(!off(d).1);
    d.live(|l| l.invoke_set_stops_tracking(false));
    assert!(off(d).1);
});

scenario!(do_not_disturb_has_three_states, |d| {
    use countlet_core::settings::Quiet;
    d.open_settings();
    let quiet = |d: &Desk| d.app().saved.settings().borrow().health.quiet(clock::utc());
    let held = |d: &Desk| d.app().announcer.is_held(Alert::Break);
    assert_eq!((quiet(d), held(d)), (Quiet::Places, false));
    d.win.in_game.set(true);
    assert!(held(d));
    d.live(|l| l.invoke_turn_quiet());
    assert_eq!((quiet(d), held(d)), (Quiet::Off, false), "off means off, also in a game");
    d.live(|l| l.invoke_pause_care(1));
    assert_eq!((quiet(d), held(d)), (Quiet::Everywhere, true));
    d.live(|l| l.invoke_turn_quiet());
    assert_eq!(quiet(d), Quiet::Off, "as it was before");
    d.live(|l| l.invoke_turn_quiet());
    assert_eq!((quiet(d), held(d)), (Quiet::Places, true));
});

scenario!(limits_are_added_changed_and_removed, closed |d| {
    d.prepare(|s| (s.usage.on, s.health.on) = (true, true));
    d.open();
    d.open_settings();
    let app = |i: usize| AppRow { app: KnownApp { exe: format!("App{i}.exe"), name: format!("App {i}") }, recorded: true };
    // The recording may answer with its own list meanwhile, so each time the list is told first.
    let add = |kind: i32, i: i32, mins: i32| {
        tell(d, Report::Apps((0..60).map(app).collect()));
        tell(d, Report::Sites(vec!["shop.example".into()]));
        d.live(|l| l.invoke_add_limit(kind, i, mins, true));
    };
    add(0, 3, 17);
    add(1, 0, 60);
    let limits = d.kept().health.limits;
    assert_eq!(limits.iter().map(|l| (l.name.as_str(), l.site, l.mins)).collect::<Vec<_>>(), [("app3.exe", false, 17), ("shop.example", true, 60)]);
    add(0, 3, 120);
    assert_eq!(d.kept().health.limits.iter().map(|l| l.mins).collect::<Vec<_>>(), [120, 60], "one for each app");
    for (kind, i) in [(0, -1), (0, 60), (1, 1)] {
        add(kind, i, 15);
    }
    assert_eq!(d.kept().health.limits.len(), 2);
    d.live(|l| l.invoke_set_limit_minutes(1, 30));
    d.live(|l| l.invoke_set_limit_pause(1, false));
    for row in [-1, 2, i32::MAX] {
        d.live(|l| l.invoke_set_limit_minutes(row, 1));
        d.live(|l| l.invoke_set_limit_pause(row, false));
        d.live(|l| l.invoke_remove_limit(row));
        d.live(|l| l.invoke_restore_limit(row));
    }
    d.live(|l| l.invoke_remove_limit(0));
    let limits = d.kept().health.limits;
    assert_eq!((limits.len(), limits[0].mins, limits[0].pause), (1, 30, false));
    for (typed, kept) in [(i32::MAX, 1440), (0, 1)] {
        d.live(|l| l.invoke_set_limit_minutes(0, typed));
        assert_eq!(d.kept().health.limits[0].mins, kept);
    }
    for i in 0..60 {
        add(0, i, 15);
    }
    assert_eq!(d.kept().health.limits.len(), HealthSettings::MOST_LIMITS);
    assert_eq!(d.said(), "You have reached the maximum number of limits");
    d.draw();
});

// ---- What is said ----

scenario!(a_limit_is_said_and_can_be_lifted_for_today, closed |d| {
    with_a_limit(d);
    tell(d, Report::Notice(at_limit("game.exe")));
    assert_eq!(d.card_name(), "Time limit reached");
    d.answer_card(true);
    assert!(!is_free(d), "15 more minutes are no change of the limit");
    tell(d, Report::Notice(at_limit("game.exe")));
    d.answer_card(false);
    assert!(is_free(d));
    d.open_settings();
    assert_eq!(d.live(|l| l.get_limits()).row_data(0).unwrap().used, "Unlimited until midnight");
    d.live(|l| l.invoke_restore_limit(0));
    assert!(!is_free(d));
    d.live(|l| l.invoke_remove_limit(0));
    // Answered after its limit was removed.
    tell(d, Report::Notice(at_limit("game.exe")));
    d.answer_card(false);
    assert!(d.kept().health.limits.is_empty());
});

scenario!(limits_for_what_is_not_in_the_lists, closed |d| {
    d.prepare(|s| (s.usage.on, s.health.on) = (true, true));
    d.open();
    d.open_settings();
    // As the window for a new limit does when it opens.
    d.live(|l| l.invoke_check_rules(0, "".into(), "".into()));
    let limits = || d.kept().health.limits.iter().map(|l| (l.name.clone(), l.title.clone())).collect::<Vec<_>>();
    let found = || d.live(|l| (l.get_found_kind(), l.get_found()));
    d.live(|l| l.invoke_browse_app());
    assert_eq!(d.win.chooses.get(), 1);
    d.news(News::AppChosen(Err("Choose an app file that ends in .exe")));
    assert_eq!(d.said(), "Choose an app file that ends in .exe");
    d.news(News::AppChosen(Ok(KnownApp { exe: "New.exe".into(), name: "New".into() })));
    assert_eq!(found(), (0, 0));
    d.live(|l| l.invoke_add_limit(0, l.get_found(), 15, true));
    let name = |text: &str| d.live(|l| l.invoke_name_site(text.into()));
    assert!(name("not a site").starts_with("Enter a website"));
    assert_eq!(name("https://www.Google.com/Images/?q=1"), "");
    assert_eq!((found(), d.live(|l| l.get_sites()).row_data(0).unwrap().name), ((1, 0), "google.com/images".into()));
    d.live(|l| l.invoke_add_limit(1, 0, 15, false));
    assert_eq!(limits(), [("new.exe".into(), "New".into()), ("google.com/images".to_owned(), "google.com/images".to_owned())]);
    d.draw();
});

scenario!(a_break_reminder_that_was_closed_does_not_come_again, closed |d| {
    with_reminders(d);
    tell(d, Report::Notice(Notice::Break { used: 50 * MIN }));
    d.card().unwrap().invoke_answered(2);
    d.settle();
    assert!(d.card().is_none());
    assert_eq!(d.state(), State::Ready, "no break has begun");
});

scenario!(notices_wait_for_each_other, closed |d| {
    with_reminders(d);
    tell(d, Report::Notice(at_limit("a.exe")));
    tell(d, Report::Notice(Notice::BedtimeSoon { bed: 1410 }));
    assert_eq!(d.card_name(), "Time limit reached");
    d.answer_card(true);
    d.run(11 * SECOND);
    assert_eq!(d.card_name(), "Your bedtime is 11:30 PM");
    d.run(21 * SECOND);
    assert!(d.card().is_none(), "nobody answered");
});

scenario!(a_break_uses_the_timer_only_if_it_is_free, closed |d| {
    with_reminders(d);
    let due = || Report::Notice(Notice::Break { used: 50 * MIN });
    tell(d, due());
    d.answer_card(true);
    assert_eq!((d.state(), d.secs()), (State::Running, 5 * 60));
    d.run(5 * MINUTE + SECOND);
    assert_eq!(d.state(), State::TimeUp);
    d.click((true, false));
    assert_eq!((d.state(), d.secs()), (State::Ready, 25 * 60), "the usual length again");
    d.click((false, false));
    d.run(MINUTE);
    tell(d, due());
    d.answer_card(true);
    assert_eq!((d.said().as_str(), d.secs()), ("Your current timer keeps running", 24 * 60));
    d.click((true, false));
    d.app().timing.set_mode(Mode::Stopwatch);
    tell(d, due());
    d.answer_card(true);
    assert_eq!((d.app().timing.mode(), d.state()), (Mode::Timer, State::Running));
});

scenario!(bedtime_in_its_three_forms, closed |d| {
    with_reminders(d);
    for (n, title) in [
        (Notice::BedtimeSoon { bed: 0 }, "Your bedtime is 12:00 AM"),
        (Notice::Bedtime { bed: 1410, wake: 420, late: false }, "It is 11:30 PM, your bedtime"),
        (Notice::Bedtime { bed: 1410, wake: 420, late: true }, "It is 10:00 AM"),
    ] {
        tell(d, Report::Notice(n));
        assert_eq!(d.card_name(), title);
        d.answer_card(false);
    }
});

scenario!(the_pill_of_the_regular_reminder_comes_and_goes, |d| {
    d.win.show_other(Rect::new(200, 100, 800, 600), None);
    let window = d.win.others().0 as isize;
    for secs in [5, 1800, 86_400] {
        tell(d, Report::Pill { secs, window });
    }
    tell(d, Report::PillOver);
    tell(d, Report::PillOver);
    // Its window has just been closed.
    d.win.other.take();
    tell(d, Report::Pill { secs: 60, window });
    d.run(MINUTE);
});

scenario!(an_installed_countlet_uses_the_notification_centre, closed |d| {
    with_a_limit_said_by(d, Way::Windows);
    d.win.notes.replace(Some(Vec::new()));
    let chosen = |tag: &str, chosen: u8| d.news(News::Noted(Answer { tag: tag.into(), chosen }));
    chosen("limit", 0);
    assert!(!is_free(d), "there is no such note");
    tell(d, Report::Notice(at_limit("game.exe")));
    assert!(d.card().is_none());
    assert_eq!(d.win.notes.borrow().as_deref(), Some(&["Time limit reached".to_owned()][..]));
    let tag = d.win.note_tags.borrow()[0].clone();
    chosen(&tag, 2);
    chosen(&tag, 0);
    assert!(!is_free(d), "a click beside the buttons has answered it");
    tell(d, Report::Notice(at_limit("game.exe")));
    chosen(&tag, 0);
    assert!(is_free(d));
    // A click on the note about a failure opens what it is about.
    crate::diag::failed(countlet_core::health::Problem::SoundPlay, 1);
    d.run(5 * SECOND);
    chosen("failure", 2);
    assert_eq!(d.page(), PageName::Help);
});

// ---- The pause screen ----

scenario!(the_pause_screen_and_its_three_ways_out, closed |d| {
    with_a_limit(d);
    d.win.show_other(Rect::new(200, 100, 800, 600), None);
    cover(d, false);
    assert_eq!(d.cover().unwrap().get_spent(), "Game: 1 hour today");
    d.draw();
    d.cover().unwrap().invoke_more();
    d.settle();
    assert!(d.cover().is_none() && !is_free(d));
    cover(d, true);
    d.cover().unwrap().invoke_free();
    d.settle();
    assert!(d.cover().is_none() && !is_free(d), "this app is no website");
    cover(d, false);
    d.cover().unwrap().invoke_free();
    d.settle();
    assert!(d.cover().is_none() && is_free(d));
    cover(d, false);
    d.cover().unwrap().invoke_close_app();
    d.run(SECOND);
    assert!(d.win.other.borrow().is_none(), "the app was asked to close");
    tell(d, Report::Covers(Vec::new()));
    assert!(d.cover().is_none());
});

scenario!(several_pause_screens_stay_on_their_windows, closed |d| {
    with_a_limit(d);
    let place = Rect::new(200, 100, 800, 600);
    let next = || {
        d.win.show_above(place, None);
        d.win.others().0 as isize
    };
    let (first, second, web) = (next(), next(), next());
    let film = Cover { site: true, name: "film.example".into(), title: "film.example".into(), spent: 30 * MIN };
    // Two windows of one app, and a website in a third one.
    let all = vec![(game(false), first), (game(false), second), (film.clone(), web)];
    tell(d, Report::Covers(all.clone()));
    let open = d.covers();
    assert_eq!(open.iter().map(|c| c.get_site()).collect::<Vec<_>>(), [false, false, true]);
    // Another app comes to the front: the same screens stay open.
    d.win.show_above(place, None);
    tell(d, Report::Covers(all.clone()));
    d.news(News::Covered);
    assert_eq!(d.covers().len(), 3);
    drop(open);
    // One window closes in the background.
    d.win.close_app(windows::Win32::Foundation::HWND(second as _));
    d.news(News::Covered);
    tell(d, Report::Covers(vec![all[0].clone(), all[2].clone()]));
    assert_eq!(d.covers().len(), 2);
    // More time for the app lifts its screen and leaves that of the website.
    d.covers()[0].invoke_more();
    d.settle();
    assert_eq!(d.covers().iter().map(|c| c.get_site()).collect::<Vec<_>>(), [true]);
    // Then the limit of the browser itself is reached, whose screen takes the place of the smaller one.
    tell(d, Report::Covers(vec![(Cover { name: "web.exe".into(), ..game(false) }, web)]));
    assert_eq!(d.covers().iter().map(|c| c.get_site()).collect::<Vec<_>>(), [false]);
    d.covers()[0].invoke_close_app();
    d.run(SECOND);
    assert!(!d.win.is_other(windows::Win32::Foundation::HWND(web as _)), "exactly this window was asked to close");
});

scenario!(the_covered_app_is_moved_minimised_or_gone, |d| {
    cover(d, false);
    assert!(d.cover().is_none(), "there is no such window");
    d.win.show_other(Rect::new(200, 100, 800, 600), None);
    cover(d, false);
    d.win.show_other(Rect::new(-100, 900, 50, 20), None);
    d.news(News::Covered);
    d.win.other.borrow_mut().as_mut().unwrap().minimised = true;
    d.news(News::Covered);
    d.win.other.take();
    d.news(News::Covered);
    // The app closed itself in the moment in which the user chose to close it.
    if let Some(c) = d.cover() {
        c.invoke_close_app();
    }
    d.run(SECOND);
    assert_eq!(d.said(), "Couldn't close this app. It may be waiting for an answer");
    d.close();
});

// ---- Sleep ----

scenario!(a_sleep_schedule, |d| {
    d.use_real_clock();
    d.open_settings();
    d.live(|l| l.invoke_set_usage(true));
    d.live(|l| l.invoke_set_sleep(true));
    d.until("the nights are there", || d.live(|l| l.get_nights()).row_count() == 7);
    d.live(|l| l.invoke_choose_bed(1385));
    d.live(|l| l.invoke_choose_wake(365));
    let s = d.kept().health.sleep;
    assert_eq!((s.on, s.bed, s.wake), (true, 1385, 365));
    assert_eq!(d.live(|l| l.get_sleep_text()), "7 h 0 min between bedtime and wake time");
    d.live(|l| l.invoke_choose_wake(1385));
    assert_eq!((d.said().as_str(), d.kept().health.sleep.wake), ("Bedtime and wake time can't be the same", 365));
    d.live(|l| l.invoke_choose_wake(150));
    assert!(d.live(|l| l.get_sleep_text()).ends_with("Most adults need 7 hours or more"));
    d.live(|l| l.invoke_choose_bed(-7));
    d.live(|l| l.invoke_choose_bed(4000));
    assert_eq!(d.kept().health.sleep.bed, 1439);
});

scenario!(a_night_is_corrected_and_the_correction_deleted, closed |d| {
    d.prepare(|s| (s.usage.on, s.health.sleep.on) = (true, true));
    d.use_real_clock();
    d.open();
    d.open_settings();
    d.live(|l| l.invoke_look_at_nights());
    let row = |i: usize| d.live(|l| l.get_nights()).row_data(i);
    d.until("the nights are there", || row(2).is_some());
    d.live(|l| l.invoke_correct_night(2, 1410, 390));
    d.until("it is corrected", || row(2).unwrap().corrected);
    assert_eq!((row(2).unwrap().text, row(2).unwrap().known), ("7 h 0 min".into(), true));
    d.live(|l| l.invoke_correct_night(2, 600, 585));
    assert_eq!(d.said(), "A night can be up to 16 hours long");
    for i in [-1, 7, i32::MAX] {
        d.live(|l| l.invoke_correct_night(i, 1410, 390));
        d.live(|l| l.invoke_use_estimate(i));
    }
    d.draw();
    d.live(|l| l.invoke_use_estimate(2));
    d.until("it is an estimate again", || !row(2).unwrap().corrected);
    d.live(|l| l.invoke_set_sleep(false));
    std::thread::sleep(std::time::Duration::from_millis(200));
    d.settle();
    assert_eq!(d.question(), "", "nothing to delete");
    d.live(|l| l.invoke_set_sleep(true));
    d.until("the nights are there", || row(2).is_some());
    d.live(|l| l.invoke_correct_night(2, 1410, 390));
    d.until("it is corrected", || row(2).unwrap().corrected);
    d.live(|l| l.invoke_set_sleep(false));
    d.until("it asks", || !d.question().is_empty());
    assert_eq!(d.question(), "Delete the nights you corrected?");
    d.answer(1);
    d.live(|l| l.invoke_set_sleep(true));
    d.until("the correction is gone", || row(2).is_some_and(|r| !r.corrected));
});

scenario!(the_user_says_what_is_a_call, closed |d| {
    d.prepare(|s| s.usage.on = true);
    d.open();
    d.open_settings();
    d.live(|l| {
        assert!(!l.get_in_call());
        l.invoke_say_call(true);
    });
    d.settle();
    d.live(|l| {
        assert!(l.get_in_call());
        l.invoke_say_call(false);
    });
    d.settle();
    assert!(!d.live(|l| l.get_in_call()));
    let row = |d: &Desk, name: &str| d.live(|l| {
        let all = l.get_callers();
        all.iter().position(|c| c.name == name).map(|i| (i as i32, all.row_data(i).unwrap()))
    });
    let (i, zoom) = row(d, "Zoom").unwrap();
    assert!(zoom.on && zoom.known);
    d.live(|l| l.invoke_turn_caller(i, false));
    d.settle();
    assert!(!row(d, "Zoom").unwrap().1.on && !d.kept().health.calls.has(false, "zoom.exe"));
    tell(d, Report::Sites(vec!["talk.example".into()]));
    d.live(|l| l.invoke_add_caller(1, 0));
    d.settle();
    let (i, talk) = row(d, "talk.example").unwrap();
    assert!(!talk.known && d.kept().health.calls.has(true, "talk.example"));
    d.live(|l| l.invoke_turn_caller(i, false));
    d.settle();
    assert!(row(d, "talk.example").is_none());
});

scenario!(no_pause_screen_opens_in_a_call, closed |d| {
    with_a_limit(d);
    d.win.show_other(Rect::new(200, 100, 800, 600), None);
    d.call(true);
    cover(d, false);
    assert!(d.cover().is_none());
    d.call(false);
    cover(d, false);
    assert!(d.cover().is_some());
});
