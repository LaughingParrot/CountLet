//! The Focus page, freezing CountLet, and TickLet that is turned off.

use super::desk::{scenario, Desk, HOUR, MINUTE, SECOND};
use crate::{
    usage::{store::KnownApp, AppRow, Report},
    win::hub::News,
    PageName,
};
use countlet_core::{
    alerts::Alert,
    care::Notice,
    engine::State,
    focus::{FocusNotice, Going},
    geometry::Rect,
    settings::Command,
};
use slint::Model;

const MIN: i64 = 60_000;

fn tell(d: &Desk, r: Report) {
    d.news(News::Usage(r));
}

fn some_apps(d: &Desk) {
    let app = |exe: &str, name: &str| AppRow { app: KnownApp { exe: exe.into(), name: name.into() }, recorded: true };
    tell(d, Report::Apps(vec![app("WINWORD.EXE", "Word"), app("b.exe", "B")]));
    tell(d, Report::Sites(vec!["docs.example".into()]));
}

fn going(left: i64) -> Report {
    Report::Focus(Some(Going { name: "Study".into(), left, within: 0, is_away: false }))
}

// ---- Focus ----

scenario!(a_focus_is_put_together, |d| {
    d.open_settings();
    some_apps(d);
    let list = |d: &Desk| d.kept().focus.list().clone();
    d.live(|l| l.invoke_name_focus("Study for my exam and nothing else".into()));
    assert_eq!(list(d).name, "Study for my exam and nothing ");
    d.live(|l| l.invoke_name_focus("  ".into()));
    assert_eq!(list(d).name, "Study for my exam and nothing ", "a name must be there");
    d.live(|l| l.invoke_name_focus("Study".into()));
    for (kind, i) in [(0, 0), (0, 0), (1, 0), (1, 5), (0, -1)] {
        d.live(|l| l.invoke_add_target(kind, i));
    }
    let rows: Vec<_> = d.live(|l| l.get_focus_targets().iter().map(|r| (r.name.to_string(), r.note.to_string())).collect());
    assert_eq!(rows, [("Word".to_owned(), "App".to_owned()), ("docs.example".to_owned(), "Website".to_owned())]);
    assert_eq!(list(d).targets[0].name, "winword.exe");
    for (typed, mins) in [((0, 0), 1), ((99, 0), 720), ((1, 30), 90)] {
        d.live(|l| l.invoke_type_focus(typed.0, typed.1));
        assert_eq!(d.live(|l| (l.get_focus_hours(), l.get_focus_minutes())), typed, "as it is typed");
        d.live(|l| l.invoke_end_focus_times());
        assert_eq!(list(d).mins, mins);
    }
    for (typed, secs) in [((0, 0), 10), ((99, 0), 3600), ((1, 30), 90)] {
        d.live(|l| l.invoke_type_focus_away(typed.0, typed.1));
        d.live(|l| l.invoke_end_focus_times());
        assert_eq!(list(d).away_secs, secs);
    }
    // Typed, and then the window was closed.
    d.live(|l| l.invoke_type_focus(0, 45));
    d.close_settings();
    assert_eq!(list(d).mins, 45);
    d.open_settings();
    d.live(|l| l.invoke_remove_target(1));
    d.live(|l| l.invoke_remove_target(8));
    assert_eq!(list(d).targets.len(), 1);
    assert_eq!(d.live(|l| (l.get_focus_short(), l.get_focus_state())), ("Study, 45 min".into(), "Off. Study for 45 min".into()));
});

scenario!(several_focuses_are_kept, |d| {
    d.open_settings();
    for _ in 0..20 {
        d.live(|l| l.invoke_add_focus());
    }
    assert_eq!(d.said(), "You have reached the maximum number of saved targets");
    assert_eq!(d.live(|l| (l.get_focus_lists().row_count(), l.get_focus_list())), (12, 11));
    d.live(|l| l.invoke_choose_focus(3));
    d.live(|l| l.invoke_name_focus("Third".into()));
    d.live(|l| l.invoke_choose_focus(-1));
    assert_eq!(d.kept().focus.chosen, 0);
    d.live(|l| l.invoke_choose_focus(99));
    assert_eq!(d.kept().focus.chosen, 11);
    for _ in 0..20 {
        d.live(|l| l.invoke_remove_focus());
    }
    let f = d.kept().focus;
    assert_eq!((f.lists.len(), f.chosen), (1, 0), "one is always there");
});

scenario!(a_focus_needs_something_to_focus_on_and_tracking, |d| {
    d.app().dialogs.open_panel();
    d.live(|l| l.invoke_turn_focus(true));
    assert_eq!((d.page(), d.said().as_str()), (PageName::Focus, "First add an app or website that you want to use"));
    some_apps(d);
    d.live(|l| l.invoke_add_target(0, 0));
    d.live(|l| l.invoke_turn_focus(true));
    assert_eq!(d.question(), "Turn on usage tracking too?");
    d.answer(0);
    assert!(!d.kept().usage.on && !d.live(|l| l.get_focus_on()));
    d.live(|l| l.invoke_freeze(1));
    d.live(|l| l.invoke_turn_focus(true));
    d.answer(1);
    d.until("it runs", || d.live(|l| l.get_focus_on()));
    let s = d.kept();
    assert_eq!((s.usage.on, s.frozen_until), (true, None));
    // The thread that counts has a real clock, so a moment may be gone.
    let left = d.live(|l| l.get_focus_short());
    assert!(["1 h 0 min left", "59 min left"].contains(&left.as_str()), "{left}");
    // Its list stays as it is meanwhile.
    d.live(|l| l.invoke_add_target(1, 0));
    d.live(|l| l.invoke_name_focus("X".into()));
    assert_eq!((d.kept().focus.list().targets.len(), d.kept().focus.list().name.as_str()), (1, "Target"));
    d.live(|l| l.invoke_turn_focus(false));
    d.until("it has ended", || !d.live(|l| l.get_focus_on()));
    // Freezing ends it as well.
    d.live(|l| l.invoke_turn_focus(true));
    d.until("it runs", || d.live(|l| l.get_focus_on()));
    d.live(|l| l.invoke_freeze(1));
    d.until("it has ended", || !d.live(|l| l.get_focus_on()));
});

scenario!(whoever_leaves_a_focus_is_asked_back, closed |d| {
    d.prepare(|s| s.alerts.of_mut(Alert::Focus).way = countlet_core::alerts::Way::Banner);
    d.open();
    tell(d, going(40 * MIN));
    let away = || Report::FocusNotice(FocusNotice::Away { ms: 5 * MIN }, 0);
    tell(d, away());
    assert_eq!(d.card_name(), "Back to your target?");
    d.answer_card(true);
    tell(d, away());
    d.answer_card(false);
    tell(d, Report::FocusNotice(FocusNotice::Over { within: 50 * MIN, whole: 60 * MIN }, 0));
    assert_eq!((d.card_name(), d.card().unwrap().get_first()), ("Your target time is over".into(), "".into()));
    d.answer_card(true);
    d.live_in_panel(|l| assert_eq!(l.get_focus_short(), "40 min left"));
    tell(d, Report::Focus(None));
});

// ---- Freeze ----

scenario!(a_frozen_countlet_says_nothing_until_it_goes_on, closed |d| {
    d.prepare(|s| (s.usage.on, s.health.on, s.health.break_on) = (true, true, true));
    d.open();
    let hidden = |d: &Desk| d.win.concealed.get();
    let due = || Report::Notice(Notice::Break { used: 50 * MIN });
    d.app().dialogs.open_panel();
    d.live(|l| l.invoke_freeze(1));
    assert!(d.live(|l| l.get_frozen()).ends_with("11:00 AM") && hidden(d));
    assert!(!d.app().tracking.is_running());
    tell(d, due());
    assert!(d.card().is_none() && d.win.rung.get() == 0);
    d.run(HOUR + SECOND);
    assert_eq!((d.live(|l| l.get_frozen()), d.kept().frozen_until), ("".into(), None));
    assert!(!hidden(d) && d.app().tracking.is_running());
    tell(d, due());
    assert!(d.card().is_some());
    d.answer_card(false);
    // A time of one's own, and an end by hand.
    d.live(|l| l.invoke_freeze_for(0, 0));
    assert_eq!(d.kept().frozen_until, None);
    d.live(|l| l.invoke_freeze_for(0, 20));
    assert!(d.kept().frozen_until.is_some() && hidden(d));
    d.live(|l| l.invoke_freeze(0));
    assert!(!hidden(d));
});

scenario!(a_timer_goes_on_while_countlet_is_frozen, closed |d| {
    d.prepare(|s| s.duration_secs = 120);
    d.open();
    d.click((false, false));
    d.app().dialogs.open_panel();
    d.live(|l| l.invoke_freeze(1));
    assert!(!d.win.concealed.get(), "it is in use");
    d.run(2 * MINUTE);
    assert_eq!((d.state(), d.win.rung.get()), (State::TimeUp, 1));
    d.run(10 * SECOND);
    assert_eq!((d.state(), d.win.concealed.get()), (State::Ready, true), "and then it rests as well");
    d.live(|l| l.invoke_toggle_run());
    assert!(!d.win.concealed.get());
});

scenario!(a_freeze_outlives_a_restart, |d| {
    d.app().dialogs.open_panel();
    d.live(|l| l.invoke_freeze(2));
    d.kept();
    d.close();
    d.open();
    assert!(d.win.concealed.get());
    d.sleep(24 * HOUR);
    assert!(!d.win.concealed.get(), "the next day");
});

// ---- TickLet turned off ----

scenario!(ticklet_can_be_turned_off_and_the_timer_still_works, |d| {
    d.open_settings();
    d.live(|l| l.invoke_turn_ticklet(false));
    assert!(d.win.concealed.get() && !d.live(|l| l.get_ticklet()));
    d.live(|l| l.invoke_type_duration(0, 1, 0));
    d.live(|l| l.invoke_end_duration());
    d.live(|l| l.invoke_toggle_run());
    d.close_settings();
    d.run(MINUTE);
    assert_eq!((d.state(), d.win.rung.get(), d.win.concealed.get()), (State::TimeUp, 1, true));
    assert_eq!(d.card_name(), "Time is up: 1 min timer", "nobody can see TickLet");
    d.run(MINUTE);
    d.kept();
    d.close();
    d.open();
    assert!(d.win.concealed.get(), "also the next time");
    // Whoever opens CountLet again looks for something to see.
    d.news(News::OpenedAgain);
    assert_eq!(d.page(), PageName::General);
    let before = d.app().stage.body.shape();
    d.live(|l| l.invoke_turn_ticklet(true));
    assert_eq!((d.win.concealed.get(), d.app().stage.body.shape()), (false, before), "where it was");
});

scenario!(turned_off_ticklet_reads_no_title_bars, |d| {
    d.app().dialogs.open_panel();
    d.live(|l| l.invoke_turn_ticklet(false));
    d.win.show_other(Rect::new(0, 0, 1920, 1080), None);
    d.run(MINUTE);
    assert!(!d.app().stage.sight.is_full(), "it does not even look");
    d.live(|l| l.invoke_turn_ticklet(true));
    d.run(SECOND);
    assert!(d.app().stage.sight.is_full());
});

scenario!(a_seat_in_the_settings_window_is_kept, |d| {
    d.open_settings();
    for (at, kept) in [(40, 40), (-1, -1), (100, 100), (900, -1), (0, 0)] {
        d.live(|l| l.invoke_place_seat(at));
        assert_eq!(d.live(|l| l.get_seat()), kept);
    }
    d.close_settings();
    assert_eq!(d.kept().seat_in_settings, Some(0));
});

// ---- The menu of the tray icon ----

scenario!(the_menu_of_the_tray_icon, |d| {
    d.win.mouse.set((1800, 1050));
    d.news(News::TrayRightClick);
    let m = d.menu().expect("it is open");
    m.invoke_dismiss();
    drop(m);
    d.settle();
    assert!(d.menu().is_none());
    d.news(News::TrayRightClick);
    d.app().dialogs.open_settings();
    assert!(d.menu().is_none(), "one takes the place of the other");
    d.news(News::TrayRightClick);
    d.news(News::TrayRightClick);
    assert!(d.menu().is_none());
    d.close_settings();
    // The panel shows the same state.
    d.app().dialogs.open_panel();
    let id = (1..20).find(|i| d.app().shortcuts.command(*i) == Some(Command::StartPause)).expect("this shortcut is set");
    d.news(News::Hotkey(id));
    d.run(SECOND);
    assert_eq!(d.live(|l| l.get_left()), "24:59 left");
});
