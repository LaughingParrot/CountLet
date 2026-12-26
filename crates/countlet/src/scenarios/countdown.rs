//! What counts down before it begins by itself, and what an old button may still do.

use super::desk::{scenario, Desk, HOUR, MINUTE, SECOND};
use crate::{
    usage::Report,
    win::{hub::News, toast::Answer},
};
use countlet_core::{
    alerts::{Alert, Way},
    care::{Cover, Notice, Warning},
    engine::State,
    focus::{FocusNotice, Going, Target},
    geometry::Rect,
    settings::{Limit, Pause, Settings},
};

const SEEN: [Way; 3] = [Way::TickLet, Way::Pill, Way::Banner];

fn on(s: &mut Settings) {
    (s.usage.on, s.health.on, s.health.break_on, s.health.rest_alone) = (true, true, true, true);
    s.health.limits = vec![Limit { name: "game.exe".into(), title: "Game".into(), mins: 60, pause: true, ..Limit::default() }];
}

fn open(d: &Desk, more: impl FnOnce(&mut Settings)) {
    d.prepare(|s| {
        on(s);
        more(s);
    });
    d.open();
    d.win.show_other(Rect::new(200, 100, 800, 600), None);
}

fn tell(d: &Desk, r: Report) {
    d.news(News::Usage(r));
}

fn due(d: &Desk) {
    tell(d, Report::Notice(Notice::Break { used: 50 * 60_000 }));
}

fn warning(left: i64) -> Report {
    let cover = Cover { site: false, name: "game.exe".into(), title: "Game".into(), spent: 3_600_000 };
    Report::Warning(Some((Warning { cover, since: 0, long: 10_000 }, left)))
}

/// What is said, and where. It is never in two places.
fn seen(d: &Desk) -> Option<(Way, String)> {
    let tail = d.win.tail.borrow().upgrade().map(|t| (Way::TickLet, t.get_note().line.to_string()));
    let pill = d.win.pill.borrow().upgrade().map(|p| (Way::Pill, p.get_note().line.to_string()));
    let card = d.card().map(|c| (Way::Banner, c.get_name().to_string()));
    let all: Vec<_> = [tail, pill, card].into_iter().flatten().collect();
    assert!(all.len() < 2, "{all:?}");
    all.into_iter().next()
}

fn answer(d: &Desk, main: bool) {
    match seen(d).expect("something can be answered").0 {
        Way::TickLet => d.win.tail.borrow().upgrade().unwrap().invoke_answered(main.into()),
        Way::Pill => d.win.pill.borrow().upgrade().unwrap().invoke_answered(main.into()),
        _ => d.card().unwrap().invoke_answered(main.into()),
    }
    d.settle();
}

/// It takes a moment to go.
fn is_gone(d: &Desk) -> bool {
    d.run(SECOND);
    seen(d).is_none()
}

fn is_free(d: &Desk) -> bool {
    d.kept().health.limits[0].free_until.is_some()
}

scenario!(the_countdown_comes_where_it_was_chosen, closed |d| {
    for way in SEEN {
        open(d, |s| s.alerts.of_mut(Alert::Break).countdown = Some(way));
        due(d);
        let line = if way == Way::Banner { "Your break starts in" } else { "Break in" };
        assert_eq!(seen(d), Some((way, format!("{line} 0:10"))));
        d.run(4 * SECOND);
        assert_eq!(seen(d), Some((way, format!("{line} 0:06"))));
        assert_eq!(d.win.rung.get(), 1, "one sound for all of it");
        d.run(7 * SECOND);
        assert!(d.rests().len() == 1 && is_gone(d));
        d.close();
        d.win.rung.set(0);
    }
});

scenario!(not_now_works_with_one_click_in_every_way, closed |d| {
    for way in SEEN {
        open(d, |s| s.alerts.of_mut(Alert::Break).countdown = Some(way));
        due(d);
        answer(d, false);
        assert!(is_gone(d));
        d.run(MINUTE);
        assert!(d.rests().is_empty());
        due(d);
        answer(d, true);
        assert!(d.rests().len() == 1 && is_gone(d), "at once");
        d.close();
    }
});

scenario!(a_limit_warns_before_it_pauses, closed |d| {
    for way in SEEN {
        open(d, |s| s.alerts.of_mut(Alert::Limit).countdown = Some(way));
        tell(d, warning(10_000));
        let line = if way == Way::Banner { "Game pauses in" } else { "Pausing in" };
        assert_eq!(seen(d), Some((way, format!("{line} 0:10"))));
        d.run(3 * SECOND);
        assert_eq!(seen(d), Some((way, format!("{line} 0:07"))));
        // The user has left the app, or the pause has come.
        tell(d, Report::Warning(None));
        assert!(is_gone(d));
        d.run(MINUTE);
        assert!(!is_free(d));
        d.close();
    }
});

scenario!(the_buttons_of_the_warning, closed |d| {
    open(d, |_| {});
    tell(d, warning(10_000));
    let c = d.card().unwrap();
    assert_eq!((c.get_first(), c.get_second(), c.get_warns()), ("15 more minutes".into(), "Unlimited for today".into(), true));
    assert!((c.get_left() - 1.0).abs() < 0.01);
    drop(c);
    answer(d, false);
    assert!(!is_free(d) && is_gone(d));
    tell(d, warning(4_000));
    assert!(d.card_name().ends_with("0:04"));
    answer(d, true);
    assert!(is_free(d));
});

scenario!(with_windows_the_last_seconds_can_be_seen, closed |d| {
    d.win.notes.replace(Some(Vec::new()));
    open(d, |s| {
        s.alerts.of_mut(Alert::Break).way = Way::Windows;
        s.health.rest_notice_secs = 60;
    });
    due(d);
    assert_eq!(d.win.notes.borrow().as_ref().unwrap()[0], "Your break starts at 10:01 AM");
    assert!(is_gone(d));
    d.run(50 * SECOND);
    assert_eq!(seen(d), Some((Way::Pill, "Break in 0:09".into())));
    assert_eq!(d.win.rung.get(), 1, "it was told already");
    d.run(10 * SECOND);
    assert!(d.rests().len() == 1 && d.win.note_tags.borrow().is_empty());
    d.rests()[0].invoke_skip();
    d.settle();
    // No, in the list of Windows.
    due(d);
    let tag = d.win.note_tags.borrow()[0].clone();
    d.news(News::Noted(Answer { tag, chosen: 0 }));
    d.run(2 * MINUTE);
    assert!(d.rests().is_empty() && is_gone(d));
});

scenario!(turning_breaks_off_stops_the_countdown, closed |d| {
    let ways: [fn(&mut Settings); 4] = [
        |s| s.health.break_on = false,
        |s| s.health.rest_alone = false,
        |s| s.health.rest_covers = false,
        |s| s.health.on = false,
    ];
    for off in ways {
        open(d, |_| {});
        due(d);
        assert!(seen(d).is_some());
        d.app().stage.saved.set(off);
        d.settle();
        assert!(is_gone(d));
        d.run(MINUTE);
        assert!(d.rests().is_empty());
        d.close();
    }
});

scenario!(freeze_a_lock_and_sleep_stop_the_countdown, closed |d| {
    let ways: [fn(&Desk); 3] =
        [|d| d.app().tracking.freeze(Some(Pause::Restart)), |d| tell(d, Report::Locked), |d| d.sleep(HOUR)];
    for stop in ways {
        open(d, |_| {});
        due(d);
        stop(d);
        d.run(30 * SECOND);
        assert!(d.rests().is_empty() && is_gone(d));
        d.close();
    }
});

scenario!(a_new_length_counts_at_once, closed |d| {
    open(d, |_| {});
    due(d);
    d.run(3 * SECOND);
    d.app().stage.saved.set(|s| s.health.rest_notice_secs = 60);
    d.settle();
    assert!(d.card_name().ends_with("0:57"), "{}", d.card_name());
    d.app().stage.saved.set(|s| s.health.rest_notice_secs = 10);
    d.run(8 * SECOND);
    assert_eq!(d.rests().len(), 1);
});

scenario!(a_longer_break_moves_its_end, closed |d| {
    open(d, |s| s.health.rest_mins = 2);
    due(d);
    answer(d, true);
    d.run(MINUTE);
    d.app().stage.saved.set(|s| s.health.rest_mins = 5);
    d.settle();
    assert_eq!(d.rests()[0].get_left(), "4:00");
    d.app().stage.saved.set(|s| s.health.rest_mins = 1);
    d.run(SECOND);
    assert!(d.rests().is_empty(), "that long is over");
});

scenario!(the_volume_changes_what_rings, closed |d| {
    open(d, |s| {
        s.alerts.of_mut(Alert::Limit).set_ring(30);
        s.alerts.volume = 50;
    });
    d.app().ring(Alert::Limit);
    let first = d.win.heard();
    assert!(first.is_some());
    d.app().stage.saved.set(|s| s.alerts.volume = 80);
    d.settle();
    assert!(d.win.heard().is_some() && d.win.rung.get() == 2);
    d.app().stage.saved.set(|s| s.health.regular_on = true);
    d.settle();
    assert_eq!(d.win.rung.get(), 2, "nothing about the sound has changed");
    d.run(31 * SECOND);
    assert!(d.win.heard().is_none(), "it ends when it would have ended");
});

scenario!(an_old_button_never_touches_a_new_timer, closed |d| {
    d.win.notes.replace(Some(Vec::new()));
    open(d, |s| {
        s.alerts.of_mut(Alert::TimeUp).way = Way::Windows;
        s.duration_secs = 60;
    });
    d.click((false, false));
    d.run(61 * SECOND);
    let tag = d.win.note_tags.borrow()[0].clone();
    d.click((false, false));
    assert!(d.win.note_tags.borrow().is_empty(), "the new timer has made it old");
    let (state, secs) = (d.state(), d.secs());
    d.news(News::Noted(Answer { tag, chosen: 1 }));
    assert_eq!((d.state(), d.secs()), (state, secs));
    assert_eq!(state, State::Running);
});

scenario!(an_old_end_target_does_nothing, closed |d| {
    d.win.notes.replace(Some(Vec::new()));
    open(d, |s| {
        s.alerts.of_mut(Alert::Focus).way = Way::Windows;
        s.focus.lists[0].targets = vec![Target { site: false, name: "word.exe".into(), title: "Word".into() }];
    });
    tell(d, Report::Focus(Some(Going { name: "Study".into(), left: 600_000, within: 0, is_away: true })));
    tell(d, Report::FocusNotice(FocusNotice::Away { ms: 300_000 }, 0));
    assert_eq!(d.win.note_tags.borrow().len(), 1);
    tell(d, Report::Focus(None));
    assert!(d.win.note_tags.borrow().is_empty());
});

scenario!(back_to_the_target_only_if_it_is_there, closed |d| {
    open(d, |s| {
        s.alerts.of_mut(Alert::Focus).way = Way::Banner;
        s.focus.lists[0].targets = vec![Target { site: false, name: "word.exe".into(), title: "Word".into() }];
    });
    let away = || Report::FocusNotice(FocusNotice::Away { ms: 300_000 }, 0);
    tell(d, away());
    let buttons = |d: &Desk| d.card().map(|c| (c.get_first().to_string(), c.get_second().to_string())).unwrap();
    assert_eq!(buttons(d), ("End target".into(), String::new()));
    d.card().unwrap().invoke_answered(2);
    d.settle();
    d.win.open_apps.replace(vec!["word.exe".into()]);
    tell(d, away());
    assert_eq!(buttons(d), ("End target".into(), "Back to target".into()));
    answer(d, true);
});

scenario!(a_note_that_was_clicked_beside_its_buttons_asks_again, closed |d| {
    d.win.notes.replace(Some(Vec::new()));
    open(d, |s| s.alerts.of_mut(Alert::Limit).way = Way::Windows);
    tell(d, Report::Notice(Notice::Limit { site: false, name: "game.exe".into(), title: "Game".into(), spent: 3_600_000 }));
    let tag = d.win.note_tags.borrow()[0].clone();
    d.news(News::Noted(Answer { tag, chosen: 2 }));
    assert_eq!(d.card_name(), "Time limit reached");
    answer(d, false);
    assert!(is_free(d));
});

scenario!(a_removed_limit_takes_its_question_with_it, closed |d| {
    open(d, |s| s.alerts.of_mut(Alert::Limit).way = Way::Banner);
    tell(d, Report::Notice(Notice::Limit { site: false, name: "game.exe".into(), title: "Game".into(), spent: 3_600_000 }));
    assert!(d.card().is_some());
    d.app().stage.saved.set(|s| s.health.limits.clear());
    d.settle();
    assert!(d.card().is_none());
});

scenario!(the_place_of_a_countdown_is_shown_when_it_is_chosen, |d| {
    d.open_settings();
    d.app().stage.saved.set(|s| {
        on(s);
        s.health.limit_warn_secs = 30;
    });
    let place = |a: Alert| Alert::ALL.iter().position(|o| *o == a).unwrap() as i32;
    for (a, counts) in [(Alert::Spent, false), (Alert::Break, true), (Alert::Limit, true)] {
        d.live(|l| l.invoke_open_alert(place(a)));
        assert_eq!(d.live(|l| l.get_alert_counts()), counts);
    }
    d.live(|l| l.invoke_choose_countdown(1));
    d.settle();
    assert_eq!(seen(d), Some((Way::Pill, "Pausing in 0:30".into())));
    assert_eq!((d.live(|l| l.get_alert_countdown()), d.kept().alerts.of(Alert::Limit).countdown), (1, Some(Way::Pill)));
    d.run(31 * SECOND);
    assert!(is_gone(d) && d.covers().is_empty());
    for (typed, kept) in [((0, 45), 45), ((0, 0), 5), ((99, 0), 300)] {
        d.live(|l| l.invoke_type_warn(typed.0, typed.1));
        d.live(|l| l.invoke_end_warn());
        assert_eq!(d.kept().health.limit_warn_secs, kept);
        assert_eq!(d.live(|l| l.get_warn_minutes() * 60 + l.get_warn_seconds()), i32::from(kept));
    }
});
