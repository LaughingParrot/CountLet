//! The break that covers the screens, and the screens without colours.

use super::desk::{scenario, Desk, HOUR, MINUTE, SECOND};
use crate::{
    usage::Report,
    win::{hub::News, window::Screen},
};
use countlet_core::{care::Notice, engine::State, geometry::Rect, settings::Settings};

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
    d.win.in_call.set(true);
    due(d);
    assert!(d.card().is_none());
    d.win.in_call.set(false);
    due(d);
    d.win.in_call.set(true);
    d.run(MINUTE);
    assert!(d.rests().is_empty());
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
