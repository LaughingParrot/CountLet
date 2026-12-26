//! The break that covers the screens, and the screens without colours.

use super::desk::{scenario, Desk, HOUR, MINUTE, SECOND};
use crate::{
    usage::Report,
    win::{hub::News, screens::Screen},
};
use countlet_core::{
    alerts::{Alert, Way},
    care::Notice,
    engine::State,
    geometry::Rect,
    settings::Settings,
};

fn on(s: &mut Settings) {
    (s.usage.on, s.health.on, s.health.break_on) = (true, true, true);
}

fn due(d: &Desk) {
    d.news(News::Usage(Report::Notice(Notice::Break { used: 50 * 60_000 })));
}

fn open(d: &Desk, more: impl FnOnce(&mut Settings)) {
    d.prepare(|s| {
        on(s);
        more(s);
    });
    d.open();
}

scenario!(a_break_covers_every_screen_until_it_is_over, closed |d| {
    open(d, |s| s.health.rest_mins = 2);
    d.win.screens.borrow_mut().push(Screen::new(Rect::new(1920, 0, 1280, 720), Rect::new(1920, 0, 1280, 700), false));
    d.click((false, false));
    due(d);
    assert!(d.rests().is_empty(), "it asks first");
    d.answer_card(true);
    assert_eq!(d.rests().iter().map(|r| r.get_main()).collect::<Vec<_>>(), [true, false]);
    assert!(d.win.calm.get());
    assert_eq!(d.rests()[1].get_left(), "2:00");
    d.run(61 * SECOND);
    assert_eq!(d.rests()[0].get_left(), "0:59");
    assert!((d.rests()[0].get_part() - 0.51).abs() < 0.01);
    due(d);
    d.answer_card(true);
    assert_eq!(d.rests()[0].get_left(), "0:59", "one is enough");
    let rung = d.win.rung.get();
    d.run(MINUTE);
    assert!(d.rests().is_empty() && !d.win.calm.get());
    assert_eq!(d.win.rung.get(), rung + 1, "its end can be heard");
    assert_eq!((d.state(), d.secs()), (State::Running, 25 * 60 - 121), "the timer of the user went on");
});

scenario!(a_break_can_be_skipped_or_put_off, closed |d| {
    open(d, |_| {});
    for later in [false, true] {
        due(d);
        d.answer_card(true);
        let r = d.rests().pop().unwrap();
        if later { r.invoke_later() } else { r.invoke_skip() }
        drop(r);
        d.settle();
        assert!(d.rests().is_empty() && !d.win.calm.get());
    }
    d.run(10 * MINUTE);
    assert!(d.rests().is_empty());
});

scenario!(monitors_come_and_go_during_a_break, closed |d| {
    open(d, |_| {});
    due(d);
    d.answer_card(true);
    d.win.screens.borrow_mut().push(Screen::new(Rect::new(1920, 0, 1280, 720), Rect::new(1920, 0, 1280, 700), false));
    d.news(News::Surroundings);
    assert_eq!(d.rests().len(), 2);
    d.win.screens.borrow_mut().pop();
    d.news(News::Surroundings);
    assert_eq!(d.rests().len(), 1);
    assert!(d.win.calm.get());
});

scenario!(the_computer_sleeps_through_a_break, closed |d| {
    open(d, |_| {});
    due(d);
    d.answer_card(true);
    d.sleep(HOUR);
    d.run(SECOND);
    assert!(d.rests().is_empty() && !d.win.calm.get());
});

scenario!(a_break_keeps_the_keyboard_until_it_is_over, closed |d| {
    open(d, |s| s.health.rest_mins = 1);
    d.win.show_other(Rect::new(200, 100, 800, 600), None);
    let app = d.win.others();
    due(d);
    assert!(!d.win.keys_kept.get(), "only the question is there");
    d.answer_card(true);
    assert!(d.win.keys_kept.get());
    d.run(SECOND);
    assert!(d.win.front().is_none(), "nothing reaches the app below");
    // The user changes to another app all the same.
    let taken = d.win.taken.get();
    d.win.show_above(Rect::new(0, 0, 500, 500), None);
    d.run(SECOND);
    assert!(d.win.front().is_none() && d.win.taken.get() > taken);
    let taken = d.win.taken.get();
    d.run(5 * SECOND);
    assert_eq!(d.win.taken.get(), taken, "once is enough");
    d.run(MINUTE);
    assert!(d.rests().is_empty() && !d.win.keys_kept.get());
    assert_eq!(d.win.front(), Some(app), "the user goes on where they were");
    // Esc ends it from anywhere, and does nothing without a break.
    d.news(News::LeaveBreak);
    due(d);
    d.answer_card(true);
    d.news(News::LeaveBreak);
    assert!(d.rests().is_empty() && !d.win.keys_kept.get());
});

scenario!(countlet_closes_in_a_break, closed |d| {
    open(d, |_| {});
    due(d);
    d.answer_card(true);
    d.close();
    assert!(d.rests().is_empty() && !d.win.calm.get());
});

scenario!(a_break_begins_by_itself_if_nobody_says_no, closed |d| {
    open(d, |s| s.health.rest_alone = true);
    due(d);
    assert_eq!(d.card_name(), "Your break starts in 20 seconds");
    d.answer_card(false);
    d.run(MINUTE);
    assert!(d.rests().is_empty());
    due(d);
    d.answer_card(true);
    assert_eq!(d.rests().len(), 1, "at once");
    d.rests()[0].invoke_skip();
    d.settle();
    due(d);
    d.run(19 * SECOND);
    assert!(d.rests().is_empty());
    d.run(2 * SECOND);
    assert!(d.rests().len() == 1 && d.card().is_none());
    d.rests()[0].invoke_skip();
    d.settle();
    // Nobody covers a call, whether it runs already or begins now.
    d.call(true);
    due(d);
    assert!(d.card().is_none());
    d.call(false);
    due(d);
    d.call(true);
    assert_eq!(d.card_name(), "Call started", "instead of the countdown");
    d.run(MINUTE);
    assert!(d.rests().is_empty() && d.card().is_none());
});

scenario!(a_break_that_begins_by_itself_is_told_where_the_user_wants, closed |d| {
    open(d, |s| {
        s.health.rest_alone = true;
        s.alerts.of_mut(Alert::Break).way = Way::TickLet;
    });
    let said = |d: &Desk| d.win.tail.borrow().upgrade().map(|t| t.get_text().to_string());
    // Nobody answers.
    due(d);
    assert_eq!((said(d).as_deref(), d.card().is_none()), (Some("Break in 20 sec"), true));
    d.run(21 * SECOND);
    assert!(d.rests().len() == 1 && said(d).is_none() && d.card().is_none());
    d.rests()[0].invoke_skip();
    d.settle();
    // A click on it asks, and both answers count.
    for start in [false, true] {
        due(d);
        d.win.tail.borrow().upgrade().unwrap().invoke_clicked();
        d.settle();
        assert_eq!(d.card_name(), "Your break starts in 20 seconds");
        d.answer_card(start);
        assert_eq!((d.rests().len(), d.card().is_none()), (usize::from(start), true));
        d.run(30 * SECOND);
        assert_eq!(d.rests().len(), usize::from(start));
    }
    d.rests()[0].invoke_skip();
    d.settle();
    // The question goes when the break begins.
    due(d);
    d.run(10 * SECOND);
    d.win.tail.borrow().upgrade().unwrap().invoke_clicked();
    d.run(11 * SECOND);
    assert!(d.rests().len() == 1 && d.card().is_none());
});

scenario!(the_countdown_before_a_break_is_the_users, closed |d| {
    open(d, |s| (s.health.rest_alone, s.health.rest_notice_secs) = (true, 60));
    due(d);
    assert_eq!(d.card_name(), "Your break starts in 1 minute");
    d.run(58 * SECOND);
    assert!(d.rests().is_empty());
    d.run(4 * SECOND);
    assert_eq!(d.rests().len(), 1);
    d.rests()[0].invoke_skip();
    d.open_settings();
    for (typed, kept) in [((1, 30), 90), ((0, 0), 5), ((99, 0), 300), ((0, 45), 45)] {
        d.live(|l| l.invoke_type_notice(typed.0, typed.1));
        assert_ne!(d.kept().health.rest_notice_secs, kept, "not while typing");
        d.live(|l| l.invoke_end_notice());
        assert_eq!(d.kept().health.rest_notice_secs, kept);
        assert_eq!(d.live(|l| l.get_notice_minutes() * 60 + l.get_notice_seconds()), i32::from(kept));
    }
    // Leaving the box by closing the window counts too.
    d.live(|l| l.invoke_type_notice(0, 30));
    d.close_settings();
    assert_eq!(d.kept().health.rest_notice_secs, 30);
});

scenario!(a_break_without_covered_screens_uses_the_timer, closed |d| {
    open(d, |s| (s.health.rest_covers, s.health.rest_alone, s.health.rest_mins) = (false, true, 7));
    due(d);
    d.answer_card(true);
    assert_eq!((d.rests().len(), d.state(), d.secs()), (0, State::Running, 7 * 60));
});

scenario!(the_choices_for_a_break, closed |d| {
    open(d, |_| {});
    d.open_settings();
    for (asked, kept) in [(12, 12), (0, 1), (500, 60)] {
        d.live(|l| l.invoke_set_rest(asked));
        assert_eq!((d.kept().health.rest_mins, d.live(|l| l.get_rest_minutes())), (kept, kept.into()));
    }
    d.live(|l| l.invoke_set_rest_alone(true));
    d.live(|l| l.invoke_set_rest_covers(false));
    let h = d.kept().health;
    assert_eq!((h.rest_alone, h.rest_covers), (true, false));
});

// ---- Grayscale ----

/// It is ten in the morning, and the night begins at eleven.
fn night(s: &mut Settings) {
    s.usage.on = true;
    (s.health.sleep.on, s.health.sleep.gray, s.health.sleep.bed, s.health.sleep.wake) = (true, true, 11 * 60, 19 * 60);
}

scenario!(the_screens_are_gray_during_the_night, closed |d| {
    d.prepare(night);
    d.open();
    d.run(59 * MINUTE);
    assert!(!d.win.gray.get());
    d.run(MINUTE);
    assert!(d.win.gray.get());
    d.run(8 * HOUR);
    assert!(!d.win.gray.get());
    // CountLet closes and opens in the middle of the next night.
    d.run(17 * HOUR);
    d.close();
    assert!(!d.win.gray.get());
    d.open();
    assert!(d.win.gray.get());
});

scenario!(half_an_hour_earlier_and_not_tonight, closed |d| {
    d.prepare(|s| {
        night(s);
        (s.health.sleep.gray_early, s.health.sleep.notify) = (true, true);
    });
    d.open();
    d.run(30 * MINUTE + SECOND);
    assert!(d.win.gray.get());
    d.news(News::Usage(Report::Notice(Notice::Bedtime { bed: 660, wake: 1140, late: false })));
    d.answer_card(false);
    assert!(!d.win.gray.get());
    d.run(2 * HOUR);
    assert!(!d.win.gray.get(), "the whole night");
    d.run(22 * HOUR);
    assert!(d.win.gray.get(), "but not the next one");
});

scenario!(grayscale_by_hand_and_for_a_try, |d| {
    d.open_settings();
    d.live(|l| l.invoke_try_gray());
    assert!(d.win.gray.get() && d.live(|l| l.get_gray_now()));
    d.run(6 * SECOND);
    assert!(!d.win.gray.get() && !d.live(|l| l.get_gray_now()));
    d.live(|l| l.invoke_turn_gray(true));
    d.run(HOUR);
    assert!(d.win.gray.get());
    d.live(|l| l.invoke_freeze(1));
    assert!(!d.win.gray.get(), "not while CountLet is frozen");
    d.live(|l| l.invoke_freeze(0));
    assert!(d.win.gray.get());
    d.live(|l| l.invoke_turn_gray(false));
    assert!(!d.win.gray.get());
});

scenario!(a_break_that_is_wanted_in_a_call_waits, closed |d| {
    open(d, |s| s.alerts.of_mut(Alert::Break).way = Way::Banner);
    due(d);
    d.call(true);
    let rung = d.win.rung.get();
    d.answer_card(true);
    assert!(d.rests().is_empty() && !d.win.keys_kept.get() && !d.win.calm.get());
    assert_eq!(d.card_name(), "On a call");
    d.run(9 * SECOND);
    assert!(d.card().is_none(), "nothing to answer");
    assert_eq!(d.win.rung.get(), rung);
});

scenario!(a_call_opens_a_break, closed |d| {
    open(d, |s| s.alerts.of_mut(Alert::Break).way = Way::Banner);
    due(d);
    d.answer_card(true);
    assert!(d.rests().len() == 1 && d.win.keys_kept.get());
    d.call(true);
    assert!(d.rests().is_empty() && !d.win.keys_kept.get() && !d.win.calm.get());
    assert_eq!(d.card_name(), "Call started");
});

scenario!(no_alert_is_heard_in_a_call, closed |d| {
    open(d, |_| {});
    let sounds = |d: &Desk, a| d.app().ring(a);
    sounds(d, Alert::TimeUp);
    assert!(d.win.heard().is_some());
    d.call(true);
    assert!(d.win.heard().is_none(), "one that rings falls silent");
    let rung = d.win.rung.get();
    Alert::ALL.into_iter().for_each(|a| sounds(d, a));
    assert_eq!(d.win.rung.get(), rung);
    d.call(false);
    sounds(d, Alert::TimeUp);
    assert!(d.win.rung.get() > rung);
});
