//! The timer and the stopwatch, from the click on the widget to the sound of the alert.

use super::desk::{scenario, Desk, HOUR, MINUTE, SECOND};
use crate::{win::hub::News, IconKind, WidgetState};
use countlet_core::{
    alerts::{Alert, Way},
    engine::{Mode, State},
    settings::{Command, Settings},
};
use slint::Model;
use std::time::Duration;

const PLAIN: (bool, bool) = (false, false);
const SHIFT: (bool, bool) = (false, true);
const CTRL: (bool, bool) = (true, false);
const BOTH: (bool, bool) = (true, true);
const MOMENT: Duration = Duration::from_millis(50);

/// The digits as the widget shows them.
fn digits(d: &Desk) -> String {
    d.app().stage.body.ui.get_digits().iter().map(|c| c.to_string()).collect()
}

fn hotkey(d: &Desk, c: Command) {
    let id = (1..20).find(|i| d.app().shortcuts.command(*i) == Some(c)).expect("this shortcut is set");
    d.news(News::Hotkey(id));
}

scenario!(a_timer_runs_to_its_end_and_rings_once, |d| {
    d.click(PLAIN);
    d.run(24 * MINUTE + 59 * SECOND);
    assert_eq!((d.state(), d.secs(), d.win.rung.get()), (State::Running, 1, 0));
    assert!(d.app().stage.body.ui.get_low());
    d.run(SECOND + MOMENT);
    assert_eq!((d.state(), d.win.heard()), (State::TimeUp, Settings::default().alerts.of(Alert::TimeUp).sound.clone()));
    d.run(2 * SECOND);
    assert_eq!((d.state(), digits(d), d.win.heard()), (State::Ready, "25:00".into(), None));
    d.run(HOUR);
    assert_eq!(d.win.rung.get(), 1);
});

scenario!(a_timer_that_restarts_goes_on_until_it_is_stopped, |d| {
    d.open_settings();
    assert_eq!(d.live(|l| l.get_time_up()), 0, "it stops, unless the user wants it otherwise");
    d.live(|l| l.invoke_type_duration(0, 1, 0));
    d.live(|l| l.invoke_end_duration());
    d.live(|l| l.invoke_choose_time_up(1));
    d.close_settings();
    d.click(PLAIN);
    for round in 1..=3 {
        d.run(MINUTE + MOMENT);
        assert_eq!((d.state(), d.win.rung.get()), (State::TimeUp, round));
        d.run(2 * SECOND);
        assert_eq!((d.state(), d.secs(), d.win.heard()), (State::Running, 60, None));
    }
    d.click(CTRL);
    d.run(HOUR);
    assert_eq!((d.state(), d.win.rung.get()), (State::Ready, 3));
    // Also the next time CountLet opens.
    d.kept();
    d.close();
    d.open();
    d.click(PLAIN);
    d.run(MINUTE + 3 * SECOND);
    assert_eq!(d.state(), State::Running);
});

scenario!(the_card_of_a_timer_that_restarts_can_stop_it, closed |d| {
    d.prepare(|s| {
        (s.duration_secs, s.restarts) = (60, true);
        s.alerts.of_mut(Alert::TimeUp).way = Way::Banner;
    });
    d.open();
    d.click(PLAIN);
    d.run(MINUTE + 5 * SECOND);
    assert_eq!((d.state(), d.card_name()), (State::Running, "Time is up: 1 min timer".into()));
    d.answer_card(true);
    assert_eq!(d.state(), State::Ready);
});

scenario!(a_break_that_the_timer_counts_is_not_repeated, closed |d| {
    d.prepare(|s| s.restarts = true);
    d.open();
    assert!(d.app().timing.start_break(5 * MINUTE));
    d.run(5 * MINUTE + 5 * SECOND);
    assert_eq!((d.state(), d.secs()), (State::Ready, 25 * 60));
});

scenario!(ticklet_counts_down_to_a_reminder, closed |d| {
    use crate::usage::Report;
    use countlet_core::ahead::Ahead;
    d.prepare(|s| (s.usage.on, s.health.on, s.health.break_on) = (true, true, true));
    d.open();
    let expect = |regular: Option<i64>, rest: Option<i64>| d.news(News::Usage(Report::Ahead(Ahead { regular, rest })));
    let shown = || d.live(|l| (l.get_digits().iter().map(String::from).collect::<String>(), l.get_state(), l.get_title().to_string()));
    let is = |time: &str, state, title: &str| (time.to_owned(), state, title.to_owned());
    d.open_settings();
    expect(None, Some(20 * 60_000));
    assert_eq!(shown().0, "25:00", "the timer, as before");
    d.live(|l| l.invoke_choose_mode(3));
    assert_eq!(shown(), is("20:00", WidgetState::Running, "Next break"));
    assert_eq!(d.live(|l| (l.get_mode(), l.get_to_reminder(), l.get_reminder_off())), (3, true, false));
    d.run(5 * MINUTE);
    assert_eq!(shown().0, "15:00");
    // There is nothing to start. The timer behind it stays as it is.
    d.click(PLAIN);
    assert_eq!((d.said().as_str(), d.state()), ("This counts down to your break", State::Ready));
    // Nobody is there, so the time stands still, and then it begins anew.
    expect(None, None);
    d.run(MINUTE);
    assert_eq!(shown(), is("15:00", WidgetState::Paused, "Next break"));
    expect(None, Some(50 * 60_000));
    assert_eq!(shown(), is("50:00", WidgetState::Running, "Next break"));
    // The timer of a break goes before it, and leaves by itself.
    assert!(d.app().timing.start_break(5 * MINUTE));
    assert_eq!((shown().0.as_str(), d.state()), ("5:00", State::Running));
    d.app().timing.end();
    assert_eq!(shown().1, WidgetState::Running);
    assert_eq!(d.state(), State::Ready);
    // The other reminder is off.
    d.live(|l| l.invoke_choose_mode(2));
    assert_eq!(shown(), is("30:00", WidgetState::Ready, "Next reminder"));
    assert_eq!(d.live(|l| (l.get_detail().to_string(), l.get_reminder_off())), ("Regular reminders are off".into(), true));
    // It is still there the next time, and the timer comes back as it was.
    d.kept();
    d.close();
    d.open();
    d.open_settings();
    assert_eq!(d.live(|l| l.get_mode()), 2);
    d.live(|l| l.invoke_choose_mode(0));
    assert_eq!((shown().0.as_str(), d.secs()), ("25:00", 25 * 60));
    d.click(PLAIN);
    assert_eq!(d.state(), State::Running);
});

scenario!(a_pause_stops_the_time_however_long_it_is, |d| {
    d.click(PLAIN);
    d.run(5 * MINUTE);
    d.click(PLAIN);
    d.run(26 * HOUR);
    assert_eq!((d.state(), d.secs()), (State::Paused, 20 * 60));
    d.click(PLAIN);
    d.run(MINUTE);
    assert_eq!((d.state(), d.secs()), (State::Running, 19 * 60));
    // With Shift it starts over.
    d.click(SHIFT);
    assert_eq!(d.secs(), 25 * 60);
    d.click(CTRL);
    assert_eq!((d.state(), d.secs(), d.win.rung.get()), (State::Ready, 25 * 60, 0));
});

scenario!(what_cannot_be_done_is_said_and_changes_nothing, |d| {
    for keys in [SHIFT, CTRL] {
        d.click(keys);
        assert_eq!((d.state(), d.said()), (State::Ready, "The timer isn't running".into()));
        d.run(3 * SECOND);
        assert_eq!(d.said(), "", "the message leaves by itself");
    }
});

scenario!(the_computer_sleeps_past_the_end, |d| {
    d.click(PLAIN);
    d.run(MINUTE);
    d.sleep(3 * HOUR);
    assert_eq!((d.state(), d.win.rung.get()), (State::TimeUp, 1), "it rings as soon as the user is back");
    d.run(3 * SECOND);
    assert_eq!(d.state(), State::Ready);
    // A shorter sleep counts as time that has passed.
    d.click(PLAIN);
    d.sleep(10 * MINUTE);
    assert_eq!((d.state(), d.secs()), (State::Running, 15 * 60));
});

scenario!(another_time_on_the_clock_of_windows_changes_no_run, |d| {
    d.click(PLAIN);
    for hours in [-30, 9000] {
        d.win.wall.set(d.win.wall.get() + hours * 3_600_000);
        d.news(News::Surroundings);
        d.run(MINUTE);
    }
    assert_eq!((d.state(), d.secs()), (State::Running, 23 * 60));
});

scenario!(any_click_ends_the_alert, closed |d| {
    d.prepare(|s| (s.duration_secs, s.alert_secs) = (1, 30));
    d.open();
    let ring = || {
        d.click(PLAIN);
        d.run(SECOND + MOMENT);
        assert!(d.win.heard().is_some());
    };
    ring();
    d.click(CTRL);
    assert_eq!((d.state(), d.win.heard()), (State::Ready, None));
    ring();
    d.click(PLAIN);
    assert_eq!((d.state(), d.win.heard()), (State::Running, None), "a new run");
    d.run(SECOND + MOMENT);
    d.run(30 * SECOND);
    assert_eq!((d.state(), d.win.heard()), (State::Ready, None), "the longest alert");
});

scenario!(the_wheel_changes_the_time_if_the_user_wants_that, |d| {
    let wheel = |by: f32| {
        d.app().stage.body.ui.invoke_turned(by);
        d.settle();
    };
    wheel(60.0);
    assert_eq!(d.secs(), 25 * 60, "not without being asked");
    d.open_settings();
    d.live(|l| l.invoke_set_scrolls(true));
    assert!(d.kept().scrolls && d.live(|l| l.get_scrolls()));
    // While it is ready, that is the length.
    wheel(120.0);
    assert_eq!((d.secs(), d.kept().duration_secs), (27 * 60, 27 * 60));
    // A touchpad sends small parts of a step.
    (0..5).for_each(|_| wheel(-10.0));
    assert_eq!(d.secs(), 27 * 60);
    wheel(-10.0);
    assert_eq!(d.secs(), 26 * 60);
    d.win.keys.set((false, true));
    wheel(-60.0);
    assert_eq!(d.secs(), 26 * 60 - 5, "a little with Shift");
    d.win.keys.set((false, false));
    // While it runs, this run changes, and with it the length that the settings show.
    d.click(PLAIN);
    d.run(5 * SECOND);
    wheel(60.0);
    assert_eq!((d.state(), d.secs(), d.kept().duration_secs), (State::Running, 27 * 60 - 10, 27 * 60 - 5));
    assert_eq!(d.live(|l| (l.get_hours(), l.get_minutes(), l.get_seconds())), (0, 26, 55));
    wheel(-60.0 * 40.0);
    assert_eq!((d.state(), d.secs()), (State::Running, 27 * 60 - 10), "it does not end by that");
    d.win.keys.set((true, false));
    wheel(60.0);
    d.win.keys.set((false, false));
    assert_eq!((d.secs(), d.kept().size), (27 * 60 - 10, 105), "Ctrl is for the size");
});

scenario!(the_wheel_wins_over_a_time_that_is_being_typed, |d| {
    let shown = || d.live(|l| (l.get_hours(), l.get_minutes(), l.get_seconds()));
    d.open_settings();
    d.live(|l| l.invoke_set_scrolls(true));
    d.live(|l| l.invoke_type_duration(0, 90, 0));
    assert_eq!(shown(), (0, 90, 0), "as typed");
    let before = d.live(|l| l.get_length_turn());
    d.app().stage.body.ui.invoke_turned(60.0);
    d.settle();
    assert_eq!((shown(), d.kept().duration_secs), ((1, 31, 0), 91 * 60));
    assert_ne!(d.live(|l| l.get_length_turn()), before, "the box with the cursor has to show it too");
    d.live(|l| l.invoke_end_duration());
    assert_eq!(d.kept().duration_secs, 91 * 60, "leaving the box does not bring the old time back");
});

scenario!(the_wheel_leaves_the_usual_length_alone_in_a_break, |d| {
    d.prepare(|s| s.scrolls = true);
    d.open();
    assert!(d.app().timing.start_break(5 * MINUTE));
    d.app().stage.body.ui.invoke_turned(60.0);
    d.settle();
    assert_eq!((d.secs(), d.kept().duration_secs), (6 * 60, 25 * 60));
});

scenario!(silence_still_shows_that_time_is_up, closed |d| {
    d.prepare(|s| {
        s.duration_secs = 2;
        s.alerts.of_mut(Alert::TimeUp).sound = None;
    });
    d.open();
    d.click(PLAIN);
    d.run(2 * SECOND + MOMENT);
    assert_eq!((d.state(), d.win.rung.get()), (State::TimeUp, 0));
});

scenario!(an_open_menu_holds_up_the_timers_but_not_the_time, |d| {
    d.click((false, false));
    d.run(SECOND);
    let before = digits(d);
    // None of the usual timers comes to its turn meanwhile.
    d.win.awake.set(d.win.awake.get() + 70 * SECOND);
    assert_eq!(digits(d), before);
    d.app().news(News::Overdue);
    assert_eq!(digits(d), "23:49");
});

scenario!(the_stopwatch_rings_at_each_interval_and_keeps_its_result, closed |d| {
    d.prepare(|s| (s.mode, s.stopwatch_every_secs) = (Mode::Stopwatch, 90));
    d.open();
    d.click(PLAIN);
    d.run(91 * SECOND);
    assert_eq!((d.state(), d.win.rung.get(), d.win.heard().is_some()), (State::Running, 1, true));
    d.run(2 * SECOND);
    assert_eq!(d.win.heard(), None);
    d.run(178 * SECOND);
    assert_eq!((digits(d), d.win.rung.get()), ("4:31".into(), 3));
    d.click(CTRL);
    assert_eq!((d.state(), digits(d), d.win.heard()), (State::Ready, "4:31".into(), None), "the result stays");
    d.click(PLAIN);
    d.run(SECOND);
    assert_eq!(d.secs(), 1, "and the next run begins at zero");
});

scenario!(a_stopwatch_can_run_for_days, closed |d| {
    d.prepare(|s| (s.mode, s.stopwatch_every_secs) = (Mode::Stopwatch, 359_999));
    d.open();
    d.click(PLAIN);
    d.sleep(120 * HOUR);
    assert_eq!((d.secs(), digits(d)), (432_000, "120:00:00".into()));
    // What passed while the computer slept is said once.
    d.run(SECOND);
    assert_eq!(d.win.rung.get(), 1);
});

scenario!(a_change_of_mode_asks_only_if_something_would_end, |d| {
    d.open_settings();
    d.live(|l| l.invoke_choose_mode(1));
    assert_eq!((d.app().timing.mode(), d.question()), (Mode::Stopwatch, String::new()));
    d.live(|l| l.invoke_toggle_run());
    d.live(|l| l.invoke_choose_mode(1));
    assert_eq!(d.question(), "", "it is this mode already");
    d.live(|l| l.invoke_choose_mode(0));
    assert_eq!((d.question(), d.app().timing.mode()), ("Stop the current stopwatch?".into(), Mode::Stopwatch));
    d.answer(0);
    assert_eq!((d.state(), d.app().timing.mode()), (State::Running, Mode::Stopwatch));
    d.live(|l| l.invoke_choose_mode(0));
    d.answer(1);
    assert_eq!((d.state(), d.app().timing.mode(), d.kept().mode), (State::Ready, Mode::Timer, Mode::Timer));
    // An answer without a question.
    d.answer(1);
    assert_eq!(d.app().timing.mode(), Mode::Timer);
});

scenario!(a_question_about_the_mode_ends_with_its_window, |d| {
    d.click(PLAIN);
    d.open_settings();
    d.live(|l| l.invoke_choose_mode(1));
    d.close_settings();
    d.open_settings();
    assert_eq!(d.question(), "");
    d.answer(1);
    assert_eq!((d.state(), d.app().timing.mode()), (State::Running, Mode::Timer));
});

scenario!(any_length_that_can_be_typed_is_usable, |d| {
    d.open_settings();
    let cases = [
        ((0, 0, 0), 1),
        ((-5, 0, 7), 7),
        ((0, 90, 90), 5490),
        ((99, 59, 59), 359_999),
        ((i32::MAX, i32::MAX, i32::MAX), 359_999),
        ((i32::MIN, i32::MIN, i32::MIN), 1),
    ];
    for ((h, m, s), secs) in cases {
        d.live(|l| l.invoke_type_duration(h, m, s));
        assert_eq!(d.secs(), secs, "{h}:{m}:{s}");
        assert_eq!(d.live(|l| (l.get_hours(), l.get_minutes(), l.get_seconds())), (h, m, s), "as it was typed");
    }
    d.live(|l| l.invoke_type_duration(0, 90, 90));
    d.live(|l| l.invoke_end_duration());
    assert_eq!(d.live(|l| (l.get_hours(), l.get_minutes(), l.get_seconds())), (1, 31, 30), "tidy once it is left");
    assert_eq!(d.kept().duration_secs, 5490);
});

/// The boxes of the duration.
fn boxes(d: &Desk) -> (i32, i32, i32) {
    d.live(|l| (l.get_hours(), l.get_minutes(), l.get_seconds()))
}

/// Types a duration and leaves the boxes.
fn enter(d: &Desk, (h, m, s): (i32, i32, i32)) {
    d.live(|l| l.invoke_type_duration(h, m, s));
    d.live(|l| l.invoke_end_duration());
}

scenario!(another_length_while_a_timer_runs_asks_first, |d| {
    for paused in [false, true] {
        d.open_settings();
        enter(d, (0, 25, 0));
        d.live(|l| l.invoke_toggle_run());
        d.run(MINUTE);
        if paused {
            d.live(|l| l.invoke_toggle_run());
        }
        let was = (d.state(), d.secs());
        d.live(|l| l.invoke_type_duration(0, 1, 0));
        assert_eq!(d.question(), "", "not at each digit");
        assert_eq!((d.state(), d.secs(), boxes(d)), (was.0, was.1, (0, 1, 0)));
        d.live(|l| l.invoke_end_duration());
        assert_eq!((d.question(), boxes(d)), ("Stop the current timer?".into(), (0, 1, 0)));
        d.answer(0);
        assert_eq!((d.state(), d.secs(), boxes(d), d.question()), (was.0, was.1, (0, 25, 0), "".into()));
        assert_eq!(d.kept().duration_secs, 25 * 60);
        enter(d, (0, 1, 0));
        d.answer(1);
        assert_eq!((d.state(), d.secs(), boxes(d)), (State::Ready, 60, (0, 1, 0)));
        assert_eq!(d.kept().duration_secs, 60);
        d.close_settings();
    }
});

scenario!(the_same_length_needs_no_question, |d| {
    d.open_settings();
    d.live(|l| l.invoke_toggle_run());
    enter(d, (0, 24, 60));
    assert_eq!((d.question(), d.state(), boxes(d)), ("".into(), State::Running, (0, 25, 0)));
    d.live(|l| l.invoke_end_duration());
    assert_eq!(d.question(), "", "the boxes were left without typing");
});

scenario!(a_question_about_the_length_ends_with_its_timer_and_its_window, closed |d| {
    d.prepare(|s| s.duration_secs = 60);
    d.open();
    d.click(PLAIN);
    d.click(BOTH);
    enter(d, (0, 2, 0));
    assert_eq!(d.question(), "Stop the current timer?", "in the quick panel too");
    d.draw();
    d.run(61 * SECOND);
    assert_eq!((d.question(), d.state(), boxes(d)), ("".into(), State::TimeUp, (0, 1, 0)));
    d.run(3 * SECOND);
    // Nothing runs any more, so the next change acts at once.
    enter(d, (0, 2, 0));
    assert_eq!((d.question(), d.secs()), ("".into(), 120));
    d.click(PLAIN);
    enter(d, (0, 3, 0));
    d.open_settings();
    assert_eq!((d.question(), boxes(d), d.state()), ("".into(), (0, 2, 0), State::Running));
    d.answer(1);
    assert_eq!(d.state(), State::Running);
});

scenario!(the_stopwatch_takes_another_interval_at_once, closed |d| {
    d.prepare(|s| s.mode = Mode::Stopwatch);
    d.open();
    d.open_settings();
    d.live(|l| l.invoke_toggle_run());
    enter(d, (0, 0, 10));
    assert_eq!((d.question(), d.state(), d.kept().stopwatch_every_secs), ("".into(), State::Running, 10));
});

scenario!(a_click_counts_anywhere_on_the_widget, |d| {
    for _pill_then_disc in 0..2 {
        let r = d.app().stage.body.shape();
        let middle = r.y + r.h / 2;
        // The left end, the edge above and the digits of the pill, or the ring and the middle of the disc.
        for at in [(r.x + 2, middle), (r.x + r.w / 2, r.y + 1), (r.x + r.w / 3, middle), (r.x + r.w - 2, middle)] {
            d.click_at(at, PLAIN);
            assert_eq!(d.state(), State::Running, "{at:?}");
            d.click_at(at, PLAIN);
            assert_eq!(d.state(), State::Paused, "{at:?}");
            d.click(CTRL);
        }
        // Beside the round end.
        d.click_at((r.x, r.y), PLAIN);
        assert_eq!((d.state(), d.said()), (State::Ready, String::new()));
        d.app().hand.switch_shape();
    }
});

scenario!(a_short_drag_does_not_click, |d| {
    let was = d.app().stage.body.shape();
    d.drag((-60, 5));
    assert_eq!(d.state(), State::Ready);
    assert_ne!(d.app().stage.body.shape(), was);
});

scenario!(the_status_names_the_length_that_was_set, |d| {
    d.open_settings();
    d.live(|l| l.invoke_set_usage(true));
    d.live(|l| l.invoke_toggle_run());
    assert_eq!(d.live(|l| l.get_detail()), "Timer, set to 25 minutes. Ends at 10:25 AM");
    d.live(|l| l.invoke_stop());
    enter(d, (0, 1, 0));
    assert_eq!(d.live(|l| (l.get_title(), l.get_detail())), ("Ready to start".into(), "Timer, set to 1 minute".into()));
});

scenario!(shortcuts_do_what_they_say, closed |d| {
    d.prepare(|s| {
        for (c, key) in [(Command::Restart, b'1'), (Command::SwitchShape, b'2'), (Command::Follow, b'3')] {
            s.shortcuts.insert(c, Some(countlet_core::hotkey::Hotkey::ctrl_alt(key.into())));
        }
    });
    d.open();
    hotkey(d, Command::StartPause);
    d.run(MINUTE);
    hotkey(d, Command::StartPause);
    assert_eq!((d.state(), d.secs()), (State::Paused, 24 * 60));
    hotkey(d, Command::Restart);
    assert_eq!((d.state(), d.secs()), (State::Running, 25 * 60));
    hotkey(d, Command::Stop);
    assert_eq!(d.state(), State::Ready);
    hotkey(d, Command::Stop);
    assert_eq!(d.said(), "The timer isn't running");
    hotkey(d, Command::SwitchShape);
    assert!(d.app().stage.body.ui.get_disc());
    hotkey(d, Command::Follow);
    assert_eq!(d.said(), "No longer following");
    hotkey(d, Command::Follow);
    assert_eq!(d.said(), "Following the active window");
    // Numbers that Windows never gave.
    for id in [0, -1, 99, i32::MAX] {
        d.news(News::Hotkey(id));
    }
    assert_eq!(d.state(), State::Ready);
});

scenario!(a_stop_at_the_very_end_does_not_swallow_the_alert, closed |d| {
    d.prepare(|s| s.duration_secs = 1);
    d.open();
    d.click(PLAIN);
    // Time is up, but nothing has noticed it yet.
    d.win.awake.set(d.win.awake.get() + SECOND);
    let id = (1..20).find(|i| d.app().shortcuts.command(*i) == Some(Command::Stop)).unwrap();
    d.app().news(News::Hotkey(id));
    assert_eq!((d.state(), d.win.rung.get()), (State::TimeUp, 1));
});

scenario!(the_wheel_at_the_very_end_does_not_swallow_the_alert, closed |d| {
    d.prepare(|s| (s.duration_secs, s.scrolls) = (1, true));
    d.open();
    d.click(PLAIN);
    // Time is up, but nothing has noticed it yet.
    d.win.awake.set(d.win.awake.get() + SECOND);
    d.app().stage.body.ui.invoke_turned(60.0);
    assert_eq!((d.state(), d.win.rung.get()), (State::TimeUp, 1));
    assert_eq!(d.kept().duration_secs, 1, "what is over is not made longer");
});

scenario!(the_wheel_at_an_interval_does_not_swallow_its_alert, closed |d| {
    d.prepare(|s| (s.mode, s.stopwatch_every_secs, s.scrolls) = (Mode::Stopwatch, 90, true));
    d.open();
    d.click(PLAIN);
    d.win.awake.set(d.win.awake.get() + 90 * SECOND);
    d.app().stage.body.ui.invoke_turned(60.0);
    assert_eq!((d.state(), d.secs(), d.win.rung.get()), (State::Running, 150, 1));
});

scenario!(the_icon_follows_the_keys_that_are_held, |d| {
    let app = d.app();
    let ui = &app.stage.body.ui;
    let r = app.stage.body.shape();
    d.win.mouse.set((r.x + r.w / 3, r.y + r.h / 2));
    ui.invoke_hovered(true);
    d.run(2 * MOMENT);
    assert_eq!(ui.get_action(), IconKind::Play, "also over the digits");
    d.win.mouse.set((r.x, r.y));
    d.run(2 * MOMENT);
    assert_eq!(ui.get_action(), IconKind::Dot, "nothing would happen in the corner");
    d.win.mouse.set((r.x + r.w - r.h / 2, r.y + r.h / 2));
    let icons = [(PLAIN, IconKind::Play), (SHIFT, IconKind::GreyDot), (CTRL, IconKind::GreyStop), (BOTH, IconKind::Gear)];
    for (keys, icon) in icons {
        d.win.keys.set(keys);
        d.run(2 * MOMENT);
        assert_eq!(ui.get_action(), icon, "{keys:?}");
    }
    // Windows did not say that the mouse has left.
    d.win.mouse.set((5, 5));
    d.run(2 * MOMENT);
    assert_eq!((ui.get_action(), app.stage.hovered.get()), (IconKind::Dot, false));
});

scenario!(ctrl_and_shift_open_the_quick_panel_and_close_it, |d| {
    d.click(BOTH);
    assert!(d.app().views.panel.borrow().is_some());
    d.live(|l| l.invoke_set_usage(true));
    d.live(|l| l.invoke_toggle_run());
    d.run(MINUTE);
    assert_eq!(d.live(|l| (l.get_title(), l.get_detail(), l.get_left())),
        ("Running".into(), "Timer, set to 25 minutes. Ends at 10:25 AM".into(), "24:00 left".into()));
    d.draw();
    d.live(|l| l.invoke_open_settings());
    let app = d.app();
    assert!(app.views.panel.borrow().is_none() && app.views.settings.borrow().is_some(), "one takes the place of the other");
});

scenario!(the_widget_in_the_settings_window_works_like_the_real_one, |d| {
    d.open_settings();
    d.live(|l| l.invoke_face_hovered(true));
    assert_eq!(d.live(|l| l.get_action()), IconKind::Play);
    d.live(|l| l.invoke_face_clicked());
    d.run(MINUTE);
    assert_eq!((d.state(), d.live(|l| l.get_title())), (State::Running, "Running".into()));
    assert_eq!(d.live(|l| l.get_action()), IconKind::Dot, "the mouse is not on that window any more");
    let nudges = d.live(|l| l.get_nudges());
    d.live(|l| l.invoke_stop());
    d.live(|l| l.invoke_stop());
    assert_eq!(d.live(|l| l.get_nudges()), nudges + 1, "it shakes as well");
});
