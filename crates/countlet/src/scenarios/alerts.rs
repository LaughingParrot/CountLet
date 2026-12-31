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
    d.win.tail.borrow().upgrade().map(|t| t.get_note().line.to_string())
}

fn pill(d: &Desk) -> Option<String> {
    d.win.pill.borrow().upgrade().map(|p| p.get_note().line.to_string())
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
        let n = Notice::Limit { site: false, name: format!("{title}.exe"), title: title.into(), spent: 3_600_000 };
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
    assert_eq!(list(d).unwrap(), ["Time for a break? · 50 min at the computer", "Time limit reached · 1 h today · A"]);
    // One more while it is open, and one that is closed.
    d.win.inbox.borrow().upgrade().unwrap().invoke_answered(1, 2);
    d.settle();
    assert_eq!(list(d).unwrap(), ["Time for a break? · 50 min at the computer"]);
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
        s.alerts.of_mut(Alert::Spent).set_most(60);
    });
    d.open();
    let form = |d: &Desk| d.win.tail.borrow().upgrade().map(|t| t.get_form());
    spent(d, 910);
    assert_eq!((form(d), tail(d).as_deref()), (Some(TailForm::Left), Some("Spent 15 min 10 s")));
    // The mouse comes to TickLet. There is always room beside it.
    let r = d.app().stage.body.shape();
    d.win.mouse.set((r.x + 8, r.y + r.h / 2));
    d.app().stage.body.ui.invoke_hovered(true);
    d.run(SECOND);
    assert_eq!((form(d), tail(d).as_deref()), (Some(TailForm::Left), Some("Spent 15 min 10 s")));
    spent(d, 20);
    assert_eq!((form(d), tail(d).as_deref()), (Some(TailForm::Left), Some("Spent 20 s")), "the newer one at once");
    assert!(pill(d).is_none(), "never beside a TickLet that can be seen");
    d.run(61 * SECOND);
    assert!(form(d).is_none());
    // TickLet is dragged away meanwhile, and the message goes with it to the side with room.
    d.win.mouse.set((900, 900));
    d.app().stage.body.ui.invoke_hovered(false);
    d.settle();
    spent(d, 30);
    assert_eq!(form(d), Some(TailForm::Left), "card {:?}, pill {:?}", d.card().map(|c| (c.get_name(), c.get_detail())), pill(d));
    d.drag((-900, 200));
    d.run(SECOND);
    assert_eq!(form(d), Some(TailForm::Right));
});

scenario!(a_crowded_title_bar_sends_the_whole_message_below_it, closed |d| {
    d.prepare(|s| {
        all_on(s);
        s.alerts.of_mut(Alert::Spent).way = Way::TickLet;
    });
    d.open();
    let bar = countlet_core::gaps::Bar { width: 1200, top: 0, height: 32, free: vec![(300, 420)], dark: None };
    d.win.show_other(Rect::new(300, 200, 1200, 600), Some(bar));
    d.news(News::Front(d.win.others().0 as isize));
    d.run(3 * SECOND);
    assert!(d.app().stage.seat.is_taken());
    spent(d, 4800);
    let t = d.win.tail.borrow().upgrade().unwrap();
    assert_eq!((t.get_form(), t.get_note().line.as_str()), (TailForm::Flap, "Spent 1 h 20 min"), "never only a time");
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
    d.live(|l| l.invoke_type_alert_time(1, 0, 3));
    assert!(d.card().is_some(), "not while typing");
    d.live(|l| l.invoke_end_alert_times());
    d.run(SECOND);
    assert!(d.card().is_none());
    // Turned off, it goes.
    d.live(|l| l.invoke_type_alert_time(1, 1, 0));
    d.live(|l| l.invoke_end_alert_times());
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
        l.invoke_type_alert_time(1, 0, 8);
        l.invoke_end_alert_times();
        l.invoke_set_in_quiet(true);
        l.invoke_choose_tone(4);
    });
    let look = s.alerts.of(Alert::Focus);
    assert_eq!((look.way, look.pop_up, look.in_quiet, look.sound.as_deref()), (Way::ALL[1], false, true, Some(Tone::ALL[4].id())));
    assert_eq!(d.live(|l| (l.get_alert_way(), l.get_alert_most().seconds, l.get_alert_tone())), (1, 8, 4));
    assert_eq!(s.alerts.of(Alert::TimeUp), Settings::default().alerts.of(Alert::TimeUp), "the others stay as they are");
    // What does not exist changes nothing.
    let same = after(d, |l| {
        l.invoke_choose_way(9);
        l.invoke_choose_tone(-3);
        l.invoke_type_alert_time(9, 1, 1);
        l.invoke_end_alert_times();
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
            d.run(30 * SECOND);
        }
    }
    assert_eq!((d.state(), d.kept().health.limits.len()), (State::Ready, 0));
});

fn due(d: &Desk) {
    d.news(News::Usage(Report::Notice(Notice::Break { used: 50 * 60_000 })));
}

fn limit(d: &Desk, title: &str) {
    let n = Notice::Limit { site: false, name: format!("{title}.exe"), title: title.into(), spent: 3_600_000 };
    d.news(News::Usage(Report::Notice(n)));
}

scenario!(a_small_message_has_its_buttons, closed |d| {
    d.prepare(|s| {
        all_on(s);
        s.alerts.of_mut(Alert::Break).way = Way::Pill;
    });
    d.open();
    d.win.show_other(Rect::new(200, 100, 800, 600), None);
    due(d);
    let p = d.win.pill.borrow().upgrade().unwrap();
    let shut = (p.get_full_width(), p.get_full_height());
    p.invoke_hovered(true);
    assert!(p.get_open() && p.get_full_height() > shut.1 && p.get_full_width() >= shut.0);
    p.invoke_answered(1);
    drop(p);
    d.run(SECOND);
    assert!(pill(d).is_none() && d.rests().len() == 1 && d.card().is_none());
});

scenario!(ticklet_grows_downwards_for_the_buttons_of_its_message, closed |d| {
    d.prepare(|s| {
        all_on(s);
        s.alerts.of_mut(Alert::Break).way = Way::TickLet;
    });
    d.open();
    due(d);
    let t = d.win.tail.borrow().upgrade().unwrap();
    let shut = t.get_high();
    t.invoke_hovered(true);
    assert!(t.get_open() && !t.get_up() && t.get_high() > shut);
    t.invoke_answered(0);
    drop(t);
    d.run(SECOND);
    assert!(tail(d).is_none() && d.rests().is_empty() && list(d).is_none());
    ask(d, true);
    assert!(list(d).is_none(), "answered is answered");
    ask(d, false);
    // Near the lower end of the screen the buttons come above it.
    d.drag((0, 960));
    d.run(SECOND);
    due(d);
    let t = d.win.tail.borrow().upgrade().unwrap();
    t.invoke_hovered(true);
    assert!(t.get_up());
});

scenario!(one_message_at_a_time, closed |d| {
    d.prepare(|s| {
        all_on(s);
        s.alerts.of_mut(Alert::Limit).way = Way::Pill;
        s.alerts.of_mut(Alert::Break).way = Way::Banner;
    });
    d.open();
    d.win.show_other(Rect::new(200, 100, 800, 600), None);
    limit(d, "A");
    due(d);
    assert!(pill(d).is_some() && d.card().is_none() && d.win.rung.get() == 1, "its sound waits too");
    d.run(4 * SECOND);
    assert!(pill(d).is_some() && d.card().is_none());
    d.run(SECOND + SECOND / 2);
    assert!(pill(d).is_none() && d.card().is_none(), "nothing for a moment");
    d.run(SECOND);
    assert!(d.card().is_some() && d.win.rung.get() == 2);
    // Alone it stays its longest time.
    d.run(18 * SECOND);
    assert!(d.card().is_some());
    d.run(3 * SECOND);
    assert!(d.card().is_none());
});

scenario!(a_missed_message_goes_to_windows_silently, closed |d| {
    d.prepare(|s| {
        all_on(s);
        for a in [Alert::Limit, Alert::Spent] {
            s.alerts.of_mut(a).way = Way::Pill;
        }
    });
    d.open();
    d.win.notes.replace(Some(Vec::new()));
    d.win.show_other(Rect::new(200, 100, 800, 600), None);
    let notes = |d: &Desk| d.win.note_tags.borrow().clone();
    limit(d, "A");
    d.run(21 * SECOND);
    assert!(pill(d).is_none() && d.win.popped.get() == 0 && d.win.rung.get() == 1);
    assert_eq!(notes(d).len(), 1);
    limit(d, "B");
    d.win.pill.borrow().upgrade().unwrap().invoke_answered(1);
    d.settle();
    assert_eq!(notes(d).len(), 1, "an answered one does not");
    spent(d, 60);
    d.run(30 * SECOND);
    assert_eq!(notes(d).len(), 1, "one without buttons does not");
    // An answer there counts, and once.
    let answer = |d: &Desk, tag: &str| d.news(News::Noted(crate::win::toast::Answer { tag: tag.into(), chosen: 0 }));
    let tag = notes(d)[0].clone();
    answer(d, &tag);
    assert!(notes(d).is_empty());
    answer(d, &tag);
    // Turned off, nothing of it stays there.
    limit(d, "C");
    d.run(21 * SECOND);
    d.open_settings();
    d.live(|l| l.invoke_turn_alert(place(Alert::Limit), false));
    assert!(notes(d).is_empty());
});

scenario!(how_long_a_sound_rings_is_its_own, closed |d| {
    d.prepare(all_on);
    d.open();
    d.open_settings();
    d.live(|l| l.invoke_open_alert(place(Alert::Break)));
    assert!(!d.live(|l| l.get_alert_rings_long()));
    d.live(|l| l.invoke_ring_long(true));
    assert_eq!(d.kept().alerts.of(Alert::Break).ring_secs, 10);
    for (typed, kept) in [((1, 0), 60), ((99, 0), 300), ((0, 0), 1), ((0, 40), 40)] {
        d.live(|l| l.invoke_type_alert_time(2, typed.0, typed.1));
        d.live(|l| l.invoke_close_alert());
        assert_eq!(d.kept().alerts.of(Alert::Break).ring_secs, kept, "also if its window closes");
        d.live(|l| l.invoke_open_alert(place(Alert::Break)));
    }
    d.close_settings();
    due(d);
    d.run(30 * SECOND);
    assert!(d.card().is_none() && d.win.heard().is_some(), "the message has left");
    d.run(11 * SECOND);
    assert!(d.win.heard().is_none());
    due(d);
    d.answer_card(false);
    assert!(d.win.heard().is_none(), "an answer ends it");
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
    let connected = |d: &Desk, all: &[&str]| d.news(News::Usage(Report::Browsers(all.iter().map(|e| Connected { exe: (*e).into(), private: None, ..Default::default() }).collect())));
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
    assert_eq!(pill(d).as_deref(), Some("Another 1 min"));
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
