//! The alerts: how each is told, how it sounds, and when nothing is said at all.

use super::desk::{scenario, Desk, HOUR, MINUTE, SECOND};
use crate::{
    usage::{browsers::Connected, store::KnownApp, AppRow, Report},
    win::hub::News,
    Live, TailForm,
};
use countlet_core::{
    alerts::{Alert, Way},
    care::Notice,
    engine::{Mode, State},
    geometry::Rect,
    settings::{Settings, OWN_SOUND},
    tones::Tone,
};
use slint::Model;

fn place(a: Alert) -> i32 {
    Alert::ALL.iter().position(|o| *o == a).unwrap() as i32
}

fn after(d: &Desk, f: impl FnOnce(&Live)) -> Settings {
    d.live(f);
    d.kept()
}

/// Everything that an alert could need is on.
fn all_on(s: &mut Settings) {
    (s.usage.on, s.usage.sites, s.health.on, s.health.sleep.on) = (true, true, true, true);
    s.updates.look = true;
    Alert::ALL.into_iter().for_each(|a| s.turn_alert(a, true));
}

fn tail(d: &Desk) -> Option<String> {
    d.win.tail.borrow().upgrade().map(|t| t.get_text().to_string())
}

fn pill(d: &Desk) -> Option<String> {
    d.win.pill.borrow().upgrade().map(|p| p.get_text().to_string())
}

fn list(d: &Desk) -> Option<Vec<String>> {
    d.win.inbox.borrow().upgrade().map(|w| w.get_all().iter().map(|t| t.text.to_string()).collect())
}

/// A right click on TickLet, or a click elsewhere.
fn ask(d: &Desk, on: bool) {
    let r = d.app().stage.body.shape();
    d.win.mouse.set(if on { (r.x + 8, r.y + r.h / 2) } else { (900, 900) });
    d.app().stage.body.ui.invoke_hovered(on);
    d.win.button.set(true);
    d.run(SECOND / 10);
    d.win.button.set(false);
    if on {
        d.app().stage.body.ui.invoke_asked();
    }
    d.run(SECOND);
}

fn spent(d: &Desk, secs: i64) {
    d.news(News::Usage(Report::Pill { secs, window: d.win.others().0 as isize }));
}

/// Whether the panel around TickLet is open.
fn panel(d: &Desk) -> bool {
    d.win.around.borrow().upgrade().is_some()
}

scenario!(messages_of_ticklet_wait_below_it, closed |d| {
    d.prepare(|s| {
        all_on(s);
        for a in [Alert::Break, Alert::Limit] {
            s.alerts.of_mut(a).way = Way::TickLet;
        }
    });
    d.open();
    let limit = |title: &str| {
        let n = Notice::Limit { site: false, name: "a.exe".into(), title: title.into(), spent: 3_600_000 };
        d.news(News::Usage(Report::Notice(n)));
    };
    let pause = || d.news(News::Usage(Report::Notice(Notice::Break { used: 3_000_000 })));
    ask(d, true);
    assert!(panel(d) && list(d).is_none(), "there is nothing yet");
    ask(d, true);
    assert!(!panel(d), "the second click closes it");
    limit("A");
    pause();
    d.app().stage.body.ui.invoke_hovered(true);
    d.run(SECOND);
    assert!(list(d).is_none() && !panel(d), "not only because the mouse comes");
    ask(d, true);
    assert_eq!(list(d).unwrap(), ["Time for a break?", "Time limit: A"]);
    // One more while it is open, and one that is closed.
    d.win.inbox.borrow().upgrade().unwrap().invoke_answered(1, 2);
    d.settle();
    assert_eq!(list(d).unwrap(), ["Time for a break?"]);
    limit("B");
    assert_eq!(list(d).unwrap().len(), 2);
    // It stays as long as the mouse does, and goes with a click elsewhere.
    d.run(2 * MINUTE);
    assert_eq!(list(d).unwrap().len(), 2);
    ask(d, false);
    assert!(list(d).is_none() && !panel(d));
    ask(d, true);
    assert!(panel(d) && list(d).is_none(), "their time is over");
    d.win.mouse.set((900, 900));
    d.run(11 * SECOND);
    assert!(!panel(d), "nobody looks at it");
    // Its buttons do what they say, and appear when the mouse comes.
    pause();
    ask(d, true);
    let w = d.win.inbox.borrow().upgrade().unwrap();
    assert!(!w.get_open());
    let r = d.app().stage.body.shape();
    d.win.mouse.set((r.x + r.w - 20, r.y + r.h + 89));
    d.run(SECOND);
    assert!(w.get_open());
    w.invoke_answered(0, 1);
    drop(w);
    d.run(SECOND);
    assert!(list(d).is_none() && tail(d).is_none() && !panel(d));
    assert_eq!(d.rests().len(), 1);
});

scenario!(one_app_has_one_reminder_in_the_list, closed |d| {
    d.prepare(|s| {
        all_on(s);
        s.alerts.of_mut(Alert::Spent).way = Way::TickLet;
    });
    d.open();
    d.win.show_other(Rect::new(200, 100, 800, 600), None);
    spent(d, 5);
    spent(d, 10);
    ask(d, true);
    assert_eq!(list(d).unwrap().len(), 1);
});

scenario!(ticklet_always_finds_a_way_to_say_it, closed |d| {
    d.prepare(|s| {
        all_on(s);
        s.alerts.of_mut(Alert::Spent).way = Way::TickLet;
        s.alerts.of_mut(Alert::Spent).stays_secs = 60;
    });
    d.open();
    let form = |d: &Desk| d.win.tail.borrow().upgrade().map(|t| t.get_form());
    spent(d, 910);
    assert_eq!((form(d), tail(d).as_deref()), (Some(TailForm::Left), Some("Spent 15 min 10 s")));
    // The mouse comes, so the text makes room and goes on beside it.
    let r = d.app().stage.body.shape();
    d.win.mouse.set((r.x + 8, r.y + r.h / 2));
    d.app().stage.body.ui.invoke_hovered(true);
    d.run(SECOND);
    assert_eq!((form(d), tail(d).as_deref()), (Some(TailForm::Flap), Some("Spent 15 min 10 s")));
    spent(d, 20);
    assert_eq!(form(d), Some(TailForm::Flap), "also from the beginning");
    assert!(pill(d).is_none(), "never beside a TickLet that can be seen");
    d.run(61 * SECOND);
    assert!(form(d).is_none());
    // TickLet is dragged away meanwhile.
    d.win.mouse.set((900, 900));
    d.app().stage.body.ui.invoke_hovered(false);
    d.settle();
    spent(d, 30);
    assert_eq!(form(d), Some(TailForm::Left));
    d.drag((-300, 200));
    d.run(SECOND);
    assert_eq!(form(d), Some(TailForm::Flap));
});

scenario!(a_changed_look_counts_at_once, closed |d| {
    d.prepare(all_on);
    d.open();
    d.win.show_other(Rect::new(200, 100, 800, 600), None);
    d.open_settings();
    d.live(|l| l.invoke_open_alert(place(Alert::Break)));
    d.news(News::Usage(Report::Notice(Notice::Break { used: 3_000_000 })));
    let rung = d.win.rung.get();
    assert!(d.card().is_some());
    d.live(|l| l.invoke_choose_way(1));
    d.run(SECOND);
    assert!(d.card().is_none() && pill(d).is_some());
    d.live(|l| l.invoke_choose_way(0));
    d.run(SECOND);
    assert!(pill(d).is_none() && tail(d).is_some());
    d.live(|l| l.invoke_choose_way(2));
    d.run(SECOND);
    assert!(tail(d).is_none());
    assert_eq!((d.card().unwrap().get_second().as_str(), d.win.rung.get()), ("Start break", rung), "its buttons, and no sound again");
    // Shorter than it has been there.
    d.live(|l| l.invoke_choose_stays(0));
    d.run(SECOND);
    assert!(d.card().is_none());
    // Turned off, it goes.
    d.live(|l| l.invoke_choose_stays(6));
    d.news(News::Usage(Report::Notice(Notice::Break { used: 3_000_000 })));
    assert!(d.card().is_some());
    d.live(|l| l.invoke_turn_alert(place(Alert::Break), false));
    assert!(d.card().is_none());
});

scenario!(a_new_look_is_shown_once_without_a_sound, closed |d| {
    d.prepare(all_on);
    d.open();
    d.win.show_other(Rect::new(200, 100, 800, 600), None);
    d.open_settings();
    d.live(|l| l.invoke_open_alert(place(Alert::Focus)));
    d.live(|l| l.invoke_choose_way(1));
    assert!(pill(d).is_some() && d.win.rung.get() == 0);
    d.run(MINUTE);
    assert!(pill(d).is_none());
    d.live(|l| l.invoke_choose_fitting(1));
    assert_eq!(d.kept().alerts.fitting, countlet_core::alerts::Fitting::InPlace);
    assert!(tail(d).is_some());
    d.run(MINUTE);
    d.live(|l| l.invoke_choose_pill_place(2));
    assert!(pill(d).is_some() && d.win.rung.get() == 0);
});

scenario!(a_card_has_only_the_buttons_that_do_something, closed |d| {
    d.prepare(|s| {
        all_on(s);
        s.alerts.of_mut(Alert::Spent).way = Way::Banner;
    });
    d.open();
    spent(d, 5);
    let without = d.card().unwrap().get_full_height();
    assert_eq!(d.card().unwrap().get_second(), "");
    d.card().unwrap().invoke_answered(2);
    d.settle();
    d.news(News::Usage(Report::Notice(Notice::Break { used: 3_000_000 })));
    assert!(without + 40.0 < d.card().unwrap().get_full_height());
});

scenario!(how_long_messages_wait_in_ticklet, closed |d| {
    d.prepare(|s| {
        all_on(s);
        s.alerts.of_mut(Alert::Break).way = Way::TickLet;
    });
    d.open();
    d.open_settings();
    for (typed, kept) in [((0, 0), 5), ((99, 0), 600), ((1, 0), 60)] {
        d.live(|l| l.invoke_type_keep(typed.0, typed.1));
        let s = after(d, |l| l.invoke_end_keep());
        assert_eq!(s.alerts.keep_secs, kept);
    }
    d.close_settings();
    for (wait, there) in [(50, true), (70, false)] {
        d.news(News::Usage(Report::Notice(Notice::Break { used: 3_000_000 })));
        d.run(wait * SECOND);
        ask(d, true);
        assert_eq!(list(d).is_some(), there, "after {wait} s");
        ask(d, false);
    }
});

scenario!(each_alert_has_one_switch_wherever_it_is_shown, closed |d| {
    d.prepare(all_on);
    d.open();
    d.open_settings();
    for a in Alert::ALL {
        for on in [false, true] {
            let s = after(d, |l| l.invoke_turn_alert(place(a), on));
            let row = d.live(|l| l.get_alerts()).row_data(place(a) as usize).unwrap();
            assert_eq!((s.has_alert(a), row.on, row.ready), (on, on, true), "{a:?}");
        }
    }
    // The same switches on the other pages.
    let s = after(d, |l| {
        l.invoke_set_break(false);
        l.invoke_set_notify_failures(false);
    });
    assert!(!s.has_alert(Alert::Break) && !s.has_alert(Alert::Failure));
    let on = |a| d.live(|l| l.get_alerts()).row_data(place(a) as usize).unwrap().on;
    assert!(!on(Alert::Break) && !on(Alert::Failure) && on(Alert::Spent));
});

scenario!(an_alert_that_cannot_come_says_what_is_missing, |d| {
    d.open_settings();
    for (a, why) in [
        (Alert::Break, "Turn on usage tracking first"),
        (Alert::Focus, "Turn on usage tracking first"),
        (Alert::Break, "Turn on Health reminders first"),
        (Alert::Bedtime, "Turn on the sleep schedule first"),
        (Alert::Browser, "Turn on website tracking first"),
    ] {
        d.live(|l| l.invoke_set_usage(!why.contains("usage")));
        let was = d.kept().has_alert(a);
        d.live(|l| l.invoke_turn_alert(place(a), !was));
        assert_eq!((d.said().as_str(), d.kept().has_alert(a)), (why, was));
        assert!(!d.live(|l| l.get_alerts()).row_data(place(a) as usize).unwrap().ready);
    }
    for i in [-1, 99] {
        d.live(|l| l.invoke_turn_alert(i, true));
        d.live(|l| l.invoke_open_alert(i));
        assert_eq!(d.live(|l| l.get_alert()), -1);
    }
});

scenario!(everything_about_one_alert_can_be_chosen, |d| {
    d.open_settings();
    d.live(|l| l.invoke_choose_way(1));
    assert_eq!(d.kept().alerts, Settings::default().alerts, "none is open");
    d.live(|l| l.invoke_open_alert(place(Alert::Focus)));
    assert_eq!(d.live(|l| l.get_alert()), place(Alert::Focus));
    let s = after(d, |l| {
        l.invoke_choose_way(1);
        l.invoke_set_pop_up(false);
        l.invoke_choose_stays(2);
        l.invoke_set_in_quiet(true);
        l.invoke_choose_tone(4);
    });
    let look = s.alerts.of(Alert::Focus);
    assert_eq!((look.way, look.pop_up, look.in_quiet, look.sound.as_deref()), (Way::ALL[1], false, true, Some(Tone::ALL[4].id())));
    assert_eq!(d.live(|l| (l.get_alert_way(), l.get_alert_stays(), l.get_alert_tone())), (1, 2, 4));
    assert_eq!(s.alerts.of(Alert::TimeUp), Settings::default().alerts.of(Alert::TimeUp), "the others stay as they are");
    // What does not exist changes nothing.
    let same = after(d, |l| {
        l.invoke_choose_way(9);
        l.invoke_choose_tone(-3);
        l.invoke_choose_stays(77);
        l.invoke_choose_windows_sound(i32::MAX);
        l.invoke_choose_pill_place(40);
    });
    assert_eq!(same.alerts, s.alerts);
    d.draw();
    d.live(|l| l.invoke_close_alert());
    assert_eq!(d.live(|l| l.get_alert()), -1);
});

scenario!(a_sound_can_be_heard_as_soon_as_it_is_chosen, |d| {
    d.open_settings();
    d.live(|l| l.invoke_open_alert(place(Alert::Limit)));
    let names: Vec<_> = d.live(|l| l.get_windows_sounds().iter().collect());
    assert!(!names.is_empty(), "Windows has sounds");
    let s = after(d, |l| l.invoke_choose_windows_sound(0));
    d.live(|l| l.invoke_choose_windows_sound(0));
    assert_eq!((d.win.heard(), d.live(|l| l.get_trying())), (s.alerts.of(Alert::Limit).sound.clone(), true));
    d.run(11 * SECOND);
    assert!(!d.live(|l| l.get_trying()), "it ends by itself");
    d.live(|l| l.invoke_choose_tone(2));
    assert!(d.win.heard().is_some());
    d.close_settings();
    assert_eq!(d.win.heard(), None, "and with its window");
    d.open_settings();
    assert_eq!(d.live(|l| l.get_alert()), -1);
    d.live(|l| l.invoke_open_alert(place(Alert::Limit)));
    let before = d.win.rung.get();
    let s = after(d, |l| l.invoke_no_sound());
    assert_eq!((s.alerts.of(Alert::Limit).sound.as_ref(), d.win.rung.get()), (None, before), "there is nothing to hear");
    assert_eq!(d.live(|l| l.get_alert_sound()), "None");
});

scenario!(the_volume_is_heard, |d| {
    d.open_settings();
    for (asked, kept) in [(35, 35), (-4, 0), (900, 100)] {
        assert_eq!(after(d, |l| l.invoke_set_volume(asked)).alerts.volume, kept);
    }
    assert_eq!(d.win.rung.get(), 3);
});

scenario!(the_users_own_sound_belongs_to_one_alert, |d| {
    d.open_settings();
    d.live(|l| l.invoke_own_sound());
    assert_eq!(d.win.chooses.get(), 0, "no alert is open");
    d.live(|l| l.invoke_open_alert(place(Alert::Break)));
    d.live(|l| l.invoke_own_sound());
    d.live(|l| l.invoke_own_sound());
    assert_eq!(d.win.chooses.get(), 1, "one window for choosing is enough");
    let own = |d: &Desk| d.kept().alerts.of(Alert::Break).own.clone();
    d.news(News::OwnSound(Ok(None)));
    assert_eq!(own(d), None);
    d.live(|l| l.invoke_own_sound());
    d.news(News::OwnSound(Err("This file can't be played")));
    assert_eq!((d.said().as_str(), own(d)), ("This file can't be played", None));
    d.live(|l| l.invoke_own_sound());
    // It answers for the alert it was opened for, also if another one is open now.
    d.live(|l| l.invoke_open_alert(place(Alert::Spent)));
    d.news(News::OwnSound(Ok(Some("Rooster.mp3".into()))));
    let s = d.kept();
    let look = s.alerts.of(Alert::Break);
    assert_eq!((look.sound.as_deref(), look.own.as_deref()), (Some(OWN_SOUND), Some("Rooster.mp3")));
    assert_eq!(s.alerts.of(Alert::Spent), Settings::default().alerts.of(Alert::Spent));
    d.news(News::OwnSound(Ok(Some("Late.mp3".into()))));
    assert_eq!(d.kept(), s, "nobody has asked for that");
});

scenario!(trying_shows_each_alert_in_each_way, closed |d| {
    d.prepare(all_on);
    d.open();
    d.win.notes.replace(Some(Vec::new()));
    d.win.show_other(Rect::new(200, 100, 800, 600), None);
    d.open_settings();
    for a in Alert::ALL {
        for (i, way) in Way::ALL.into_iter().enumerate() {
            d.live(|l| l.invoke_open_alert(place(a)));
            d.live(|l| l.invoke_choose_way(i as i32));
            d.win.notes.replace(Some(Vec::new()));
            d.live(|l| l.invoke_try_alert());
            let by_itself = matches!(a, Alert::TimeUp | Alert::Interval);
            let seen = match way {
                Way::TickLet if by_itself => d.live(|l| l.get_trying_face()),
                Way::TickLet => tail(d).is_some(),
                Way::Pill => pill(d).is_some(),
                Way::Banner => d.card().is_some(),
                Way::Windows => d.win.notes.borrow().as_ref().is_some_and(|n| n.len() == 1),
            };
            assert!(seen, "{a:?} as {way:?}");
            // Nothing has really happened, so an answer does no harm.
            if let Some(c) = d.card() {
                c.invoke_answered(1);
            }
            d.app().announcer.close_pill();
            d.run(30 * SECOND);
        }
    }
    assert_eq!((d.state(), d.kept().health.limits.len()), (State::Ready, 0));
});

scenario!(a_small_message_opens_its_card, closed |d| {
    d.prepare(|s| {
        all_on(s);
        s.alerts.of_mut(Alert::Break).way = Way::Pill;
    });
    d.open();
    d.news(News::Usage(Report::Notice(Notice::Break { used: 50 * 60_000 })));
    assert!(d.card().is_none() && pill(d).is_some());
    let p = d.win.pill.borrow().upgrade().unwrap();
    p.invoke_pressed();
    p.invoke_released();
    drop(p);
    d.settle();
    assert_eq!(d.card().unwrap().get_second(), "Start break");
});

scenario!(the_end_of_the_timer_in_another_way, closed |d| {
    d.prepare(|s| {
        s.duration_secs = 60;
        s.alerts.of_mut(Alert::TimeUp).way = Way::Banner;
    });
    d.open();
    d.click((false, false));
    d.run(MINUTE + SECOND);
    assert_eq!((d.card_name(), d.win.rung.get()), ("Time is up: 1 min timer".into(), 1));
    d.answer_card(true);
    assert_eq!(d.state(), State::Running, "again");
    d.open_settings();
    d.live(|l| l.invoke_turn_alert(place(Alert::TimeUp), false));
    d.run(MINUTE + SECOND);
    assert!(d.card().is_none() && d.win.rung.get() == 1, "it is turned off");
});

// ---- Do not disturb ----

scenario!(the_list_of_quiet_apps_and_games, closed |d| {
    d.prepare(all_on);
    d.open();
    d.open_settings();
    let app = |exe: &str, name: &str| AppRow { app: KnownApp { exe: exe.into(), name: name.into() }, recorded: true };
    d.news(News::Usage(Report::Apps(vec![app("Zoom.exe", "Zoom Meetings"), app("b.exe", "B")])));
    let rows = |d: &Desk| d.live(|l| l.get_quiet().iter().map(|r| (r.name.to_string(), r.note.to_string())).collect::<Vec<_>>());
    d.live(|l| l.invoke_add_quiet(0));
    d.live(|l| l.invoke_add_quiet(0));
    d.live(|l| l.invoke_add_quiet(7));
    assert_eq!(rows(d), [("Zoom Meetings".to_owned(), "Added by you".to_owned())]);
    d.live(|l| l.invoke_save_care_rules(2, "zoom.exe\n! a note\ngame*".into(), "".into()));
    assert_eq!(rows(d)[1], ("game*".to_owned(), "Your rule".to_owned()));
    // The note among the rules stays where it is.
    d.live(|l| l.invoke_remove_quiet(0));
    assert_eq!(d.kept().health.quiet_apps.text(), "! a note\ngame*");
    d.live(|l| l.invoke_remove_quiet(5));
    d.live(|l| l.invoke_remove_quiet(-1));
    assert_eq!(rows(d).len(), 1);
});

scenario!(do_not_disturb_for_a_while, closed |d| {
    d.prepare(all_on);
    d.open();
    d.app().dialogs.open_panel();
    for (how, long) in [(1, HOUR), (3, 15 * MINUTE)] {
        d.live(|l| l.invoke_pause_care(how));
        d.run(long - MINUTE);
        assert!(!d.live(|l| l.get_care_paused()).is_empty(), "{how}");
        d.run(2 * MINUTE);
        assert_eq!((d.live(|l| l.get_care_paused()), d.kept().health.paused_until), ("".into(), None), "by itself");
    }
    d.live(|l| l.invoke_pause_care_for(2, 30));
    assert_eq!(d.live(|l| l.get_care_paused()), "Until 1:47 PM");
    d.live(|l| l.invoke_pause_care(0));
    assert_eq!(d.kept().health.paused_until, None);
});

scenario!(the_extension_of_an_open_browser_has_stopped, closed |d| {
    d.prepare(all_on);
    d.open();
    let connected = |d: &Desk, all: &[&str]| d.news(News::Usage(Report::Browsers(all.iter().map(|e| Connected { exe: (*e).into(), private: None }).collect())));
    d.win.open_apps.replace(vec!["chrome.exe".into()]);
    connected(d, &["chrome.exe", "firefox.exe"]);
    // It was only updated.
    connected(d, &["firefox.exe"]);
    d.run(10 * SECOND);
    connected(d, &["chrome.exe", "firefox.exe"]);
    d.run(MINUTE);
    assert!(d.card().is_none());
    // The browser itself was closed.
    connected(d, &["chrome.exe"]);
    d.run(MINUTE);
    assert!(d.card().is_none());
    connected(d, &[]);
    d.run(21 * SECOND);
    assert_eq!(d.card_name(), "The extension in Google Chrome has stopped");
    d.answer_card(true);
    assert_eq!(d.page(), crate::PageName::Tracking);
    connected(d, &["chrome.exe"]);
    d.live(|l| l.invoke_set_save_sites(false));
    connected(d, &[]);
    d.run(MINUTE);
    assert!(d.card().is_none(), "nobody needs it now");
});

scenario!(an_interval_of_the_stopwatch_can_be_told_elsewhere, closed |d| {
    d.prepare(|s| {
        (s.mode, s.stopwatch_every_secs) = (Mode::Stopwatch, 60);
        s.alerts.of_mut(Alert::Interval).way = Way::Pill;
    });
    d.open();
    d.click((false, false));
    d.run(MINUTE + SECOND);
    assert_eq!(pill(d).as_deref(), Some("Another 1 min on the stopwatch"));
    assert_eq!(d.state(), State::Running);
});

scenario!(out_of_sight_an_interval_is_told_by_a_card, closed |d| {
    d.prepare(|s| {
        (s.mode, s.stopwatch_every_secs) = (Mode::Stopwatch, 60);
        s.alerts.of_mut(Alert::Interval).way = Way::Banner;
        s.ticklet = false;
    });
    d.open();
    d.open_settings();
    d.live(|l| l.invoke_toggle_run());
    d.close_settings();
    let rung = d.win.rung.get();
    d.run(MINUTE + SECOND);
    assert_eq!((d.card_name().as_str(), d.win.rung.get()), ("Another 1 min on the stopwatch", rung + 1));
});
