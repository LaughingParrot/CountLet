//! Where the widget is: on one or more screens, in a title bar, and over a full-screen app.

use super::desk::{scenario, Desk, MINUTE, SECOND};
use crate::{
    parts::message::Speaker,
    usage::{store::KnownApp, AppRow, Report},
    win::{hub::News, screens::Screen},
    TailForm,
};
use countlet_core::{
    alerts::{Alert, Way},
    engine::State,
    finding::{Finding, Level},
    gaps::Bar,
    geometry::{overlap, Anchor, Rect},
    settings::{Place, Shape, Theme, WhenFloating, WhenFull},
};
use slint::Model;
use std::time::Duration;

const FILM: Rect = Rect { x: 0, y: 0, w: 1920, h: 1080 };
const WINDOW: Rect = Rect { x: 200, y: 100, w: 1200, h: 800 };

fn shape(d: &Desk) -> Rect {
    d.app().stage.body.shape()
}

fn is_inside(r: Rect, area: Rect) -> bool {
    r.x >= area.x && r.y >= area.y && r.x + r.w <= area.x + area.w && r.y + r.h <= area.y + area.h
}

fn bar(free: &[(i32, i32)]) -> Option<Bar> {
    Some(Bar { width: 1200, top: 0, height: 32, free: free.to_vec(), dark: None })
}

/// Another app comes to the front.
fn front(d: &Desk, frame: Rect, bar: Option<Bar>) {
    d.win.show_other(frame, bar);
    d.news(News::Front(d.win.others().0 as isize));
    d.run(SECOND);
}

fn sits(d: &Desk) -> bool {
    d.app().stage.seat.is_taken()
}

scenario!(it_begins_at_the_top_right_and_stays_where_it_is_put, |d| {
    let first = shape(d);
    assert!(is_inside(first, Rect::new(1700, 0, 220, 100)), "{first:?}");
    d.drag((-900, 400));
    let there = shape(d);
    assert_eq!((there.x - first.x, there.y - first.y), (-900, 400));
    d.close();
    d.open();
    assert_eq!(shape(d), there);
    assert_eq!(d.kept().snap.place, Place::Free);
});

scenario!(it_cannot_be_dragged_off_the_screen, |d| {
    for by in [(9000, 0), (0, 9000), (-9000, -9000), (9000, -9000)] {
        d.drag(by);
        assert!(is_inside(shape(d), FILM), "{by:?}: {:?}", shape(d));
    }
});

scenario!(a_shaky_click_is_no_move, |d| {
    let before = shape(d);
    d.drag((3, -3));
    assert_eq!((shape(d).x, shape(d).y, d.state()), (before.x, before.y, State::Running), "it is a click");
});

scenario!(a_drag_whose_end_windows_never_told, |d| {
    let app = d.app();
    let ui = &app.stage.body.ui;
    let from = shape(d);
    d.win.mouse.set((from.x + 20, from.y + 20));
    d.win.button.set(true);
    ui.invoke_pressed();
    d.win.mouse.set((from.x - 280, from.y + 320));
    ui.invoke_dragged();
    // The screen is locked, and the release goes elsewhere.
    d.win.button.set(false);
    d.until("the drag is given up", || {
        ui.invoke_dragged();
        !app.stage.grip.is_pressed()
    });
    let there = shape(d);
    d.win.mouse.set((5, 5));
    ui.invoke_dragged();
    d.run(SECOND);
    assert_eq!(shape(d), there, "it does not follow the mouse any more");
    assert_eq!(d.kept().position, Some(there.fixed_edge(app.stage.body.anchor())));
});

scenario!(a_screen_is_unplugged_while_the_widget_is_on_it, |d| {
    let second = Screen::new(Rect::new(-2560, -300, 2560, 1440), Rect::new(-2560, -300, 2560, 1392), false);
    d.win.screens.borrow_mut().push(second);
    d.news(News::Surroundings);
    d.drag((-3000, 200));
    assert!(is_inside(shape(d), second.work), "{:?}", shape(d));
    d.win.screens.borrow_mut().pop();
    d.news(News::Surroundings);
    assert!(is_inside(shape(d), FILM), "{:?}", shape(d));
    // A smaller resolution, and a taskbar at the left.
    d.drag((9000, 9000));
    *d.win.screens.borrow_mut() = vec![Screen::new(Rect::new(0, 0, 1024, 768), Rect::new(60, 0, 964, 768), true)];
    d.news(News::Surroundings);
    assert!(is_inside(shape(d), Rect::new(60, 0, 964, 768)), "{:?}", shape(d));
    d.open_settings();
    d.draw();
});

scenario!(no_screen_at_all_for_a_moment, |d| {
    d.click((false, false));
    let all = d.win.screens.take();
    d.news(News::Surroundings);
    d.run(MINUTE);
    d.click((true, true));
    d.open_settings();
    d.close_settings();
    d.win.screens.replace(all);
    d.news(News::Surroundings);
    assert!(is_inside(shape(d), FILM), "{:?}", shape(d));
    assert_eq!((d.state(), d.secs()), (State::Running, 24 * 60));
});

scenario!(the_shape_changes_around_the_edge_it_is_near, |d| {
    let edges = |d: &Desk| (shape(d).x, shape(d).x + shape(d).w);
    let right = edges(d).1;
    d.app().hand.switch_shape();
    assert_eq!((edges(d).1, shape(d).w), (right, shape(d).h), "a disc at the same right edge");
    d.app().hand.switch_shape();
    d.drag((-1800, 0));
    let left = edges(d).0;
    d.app().hand.switch_shape();
    assert_eq!((edges(d).0, d.app().stage.body.anchor()), (left, Anchor::Left));
    // More digits make the pill wider, but never push it off the screen.
    d.app().hand.switch_shape();
    d.drag((9000, 0));
    d.app().timing.set_length(359_999);
    d.run(SECOND);
    assert!(is_inside(shape(d), FILM), "{:?}", shape(d));
});

// ---- Title bars ----

scenario!(it_sits_in_the_title_bar_of_the_app_in_front, |d| {
    front(d, WINDOW, bar(&[(300, 1000)]));
    assert!(sits(d));
    let r = shape(d);
    assert!(is_inside(r, Rect::new(500, 100, 700, 32)), "{r:?}");
    // The window moves, and the widget with it.
    d.win.show_other(Rect { x: 260, y: 150, ..WINDOW }, bar(&[(300, 1000)]));
    d.news(News::Moved(d.win.others().0 as isize));
    assert_eq!((shape(d).x - r.x, shape(d).y - r.y), (60, 50));
    // Tabs leave room only for the disc, then for nothing.
    d.win.show_other(WINDOW, bar(&[(500, 545)]));
    d.run(4 * SECOND);
    assert!(sits(d) && d.app().stage.body.ui.get_disc());
    d.win.show_other(WINDOW, bar(&[]));
    d.run(4 * SECOND);
    assert!(!sits(d) && !d.app().stage.body.ui.get_disc());
    assert!(is_inside(shape(d), FILM));
});

scenario!(in_a_narrow_gap_it_gets_smaller_before_it_floats, |d| {
    let look = |d: &Desk, gap| {
        d.win.show_other(WINDOW, bar(&[(500, 500 + gap)]));
        d.run(4 * SECOND);
        let r = shape(d);
        assert!(!sits(d) || is_inside(r, Rect::new(200 + 500, 100, gap, 32)), "{gap}: {r:?}");
        (sits(d), d.app().stage.body.ui.get_disc(), r.h)
    };
    front(d, WINDOW, bar(&[(500, 900)]));
    let (full, floating) = (shape(d).h, 44);
    let all: Vec<_> = (18..160).rev().map(|gap| look(d, gap)).collect();
    let first = |sits, disc, small: bool| all.iter().position(|a| (a.0, a.1) == (sits, disc) && (a.2 < full) == small);
    let order = [first(true, false, false), first(true, false, true), first(true, true, false), first(true, true, true), first(false, false, false)];
    assert!(order.iter().all(Option::is_some) && order.is_sorted(), "pill, smaller pill, disc, smaller disc, floating: {order:?}");
    assert!(all.iter().filter(|a| a.0).all(|a| a.2 >= 20), "{all:?}");
    assert_eq!(shape(d).h, floating, "it floats as large as before");
    assert_eq!(look(d, 400), (true, false, full), "with room again it is as it was");
});

scenario!(its_window_closes_or_is_minimised, |d| {
    let id = d.win.others().0 as isize;
    front(d, WINDOW, bar(&[(300, 1000)]));
    let sat = shape(d);
    d.win.other.take();
    d.news(News::Gone(id));
    d.run(SECOND);
    super::one::floats_at(d, sat);
    front(d, WINDOW, bar(&[(300, 1000)]));
    assert!(sits(d));
    let seat = shape(d);
    d.win.other.borrow_mut().as_mut().unwrap().minimised = true;
    d.news(News::Gone(id));
    d.run(SECOND);
    let waits = shape(d);
    assert!(!sits(d) && (waits.y - seat.y).abs() < 20, "no app is in use, so it stays: {waits:?}");
    // News about windows that are long gone.
    for old in [0, -1, id, 12345] {
        d.news(News::Gone(old));
        d.news(News::Moved(old));
    }
    assert_eq!(shape(d), waits);
    front(d, WINDOW, bar(&[(300, 1000)]));
    assert_eq!((sits(d), shape(d)), (true, seat));
});

scenario!(when_its_window_closes_it_goes_to_the_next_one, |d| {
    front(d, WINDOW, bar(&[(300, 1000)]));
    assert!(sits(d));
    let closed = d.win.others().0 as isize;
    d.win.show_next(Rect { x: 600, y: 200, ..WINDOW }, bar(&[(300, 1000)]));
    // Only that it closed is told, not what is in front now.
    d.news(News::Gone(closed));
    d.run(SECOND);
    assert!(sits(d) && is_inside(shape(d), Rect::new(900, 200, 700, 32)), "{:?}", shape(d));
});

scenario!(dropping_it_on_a_title_bar_and_taking_it_off, |d| {
    d.app().snap.set_title_bar(false);
    front(d, WINDOW, bar(&[(300, 1000)]));
    assert!(!sits(d), "the user does not want it");
    d.app().snap.set_title_bar(true);
    d.run(SECOND);
    d.drag((0, 600));
    assert_eq!((sits(d), d.kept().snap.place), (false, Place::Free));
    let r = shape(d);
    d.drag((900 - r.x, 116 - (r.y + r.h / 2)));
    d.run(SECOND);
    let kept = d.kept();
    assert_eq!((sits(d), kept.snap.place), (true, Place::TitleBar));
    assert!(kept.snap.spots.contains_key("editor.exe"), "{:?}", kept.snap.spots);
    d.app().snap.set_title_bar(false);
    d.run(SECOND);
    assert_eq!((sits(d), d.kept().snap.place), (false, Place::Free));
});

scenario!(a_window_that_never_shows_its_bar, |d| {
    front(d, WINDOW, None);
    d.run(5 * SECOND);
    assert!(!sits(d));
    d.win.show_other(WINDOW, bar(&[(300, 1000)]));
    d.run(4 * SECOND);
    assert!(sits(d), "now it does");
});

scenario!(another_shape_acts_at_once_in_a_title_bar, |d| {
    front(d, WINDOW, bar(&[(300, 1000)]));
    let pill = shape(d);
    let is_disc = |d: &Desk| shape(d).w == shape(d).h;
    for switch in [|d: &Desk| d.app().hand.switch_shape(), |d: &Desk| d.live(|l| l.invoke_choose_shape(1 - l.get_shape()))] {
        d.open_settings();
        switch(d);
        d.run(SECOND);
        assert!(sits(d) && is_disc(d), "{:?}", shape(d));
        switch(d);
        d.run(SECOND);
        assert_eq!((sits(d), shape(d)), (true, pill), "without waiting for anything else");
        d.close_settings();
    }
    // Room for a disc only: the pill comes as soon as there is room.
    d.win.show_other(WINDOW, bar(&[(500, 545)]));
    d.run(4 * SECOND);
    d.app().hand.switch_shape();
    d.app().hand.switch_shape();
    d.run(SECOND);
    assert!(sits(d) && is_disc(d));
    d.win.show_other(WINDOW, bar(&[(300, 1000)]));
    d.run(4 * SECOND);
    assert!(sits(d) && !is_disc(d));
});

// ---- Its messages ----

/// The message and TickLet are one piece, or the message lies beside it without touching it.
fn is_whole(d: &Desk, place: &str) -> TailForm {
    let (r, at) = (d.app().stage.seen_at(), d.win.tail_at.get());
    let t = d.win.tail.borrow().upgrade().unwrap_or_else(|| panic!("{place}: no message"));
    let (body, dark) = (t.get_body() * d.app().stage.body.scale(), d.app().stage.body.ui.get_dark());
    let form = t.get_form();
    if form == TailForm::Flap {
        assert!(!overlap(r, at), "{place}: {r:?} {at:?}");
    } else {
        assert!((body - r.w as f32).abs() < 0.6 && (at.y - r.y).abs() <= 2 && (at.h - r.h).abs() <= 1, "{place}: {r:?} {at:?} {body}");
        let start = if form == TailForm::Right { at.x } else { at.x + at.w - r.w };
        assert_eq!(start, r.x, "{place}: its empty end lies behind TickLet");
        assert!(d.app().stage.body.ui.get_speaks(), "{place}: no edge of its own");
        // The time is drawn on the ground of the message, whatever the bar below is like.
        assert_eq!(dark, d.app().stage.is_dark(), "{place}");
    }
    form
}

scenario!(a_message_and_ticklet_are_one_piece_wherever_it_is, closed |d| {
    d.prepare(|s| {
        (s.theme, s.usage.on, s.health.on) = (Theme::Dark, true, true);
        s.turn_alert(Alert::Spent, true);
        s.alerts.of_mut(Alert::Spent).way = Way::TickLet;
    });
    d.open();
    let light = |free: &[(i32, i32)]| bar(free).map(|b| Bar { dark: Some(false), ..b });
    let check = |place: &str, wanted: &[TailForm]| {
        d.news(News::Usage(Report::Pill { secs: 4800, window: d.win.others().0 as isize }));
        let form = is_whole(d, place);
        assert!(wanted.contains(&form), "{place}: {form:?}");
        // The mouse comes to TickLet, and leaves.
        for on in [true, false] {
            d.app().stage.body.ui.invoke_hovered(on);
            d.run(SECOND / 5);
            is_whole(d, &format!("{place}, mouse {on}"));
        }
        d.run(30 * SECOND);
        assert!(d.win.tail.borrow().upgrade().is_none(), "{place}: it leaves");
    };
    let beside = [TailForm::Right, TailForm::Left];
    for look in [Shape::Pill, Shape::Disc] {
        if (d.kept().shape == Shape::Disc) != (look == Shape::Disc) {
            d.app().hand.switch_shape();
        }
        d.app().snap.set_taskbar(false);
        d.app().snap.set_title_bar(false);
        front(d, WINDOW, None);
        check("floating", &beside);
        // Taken out of the taskbar by hand, it floats until the user wants it in a bar again.
        d.app().snap.set_title_bar(true);
        front(d, WINDOW, light(&[(300, 1000)]));
        assert!(sits(d), "{look:?}");
        check("title bar", &beside);
        assert!(!d.app().stage.body.ui.get_dark(), "afterwards it suits the light bar again");
        front(d, WINDOW, light(&[(500, 625)]));
        assert!(sits(d));
        // The smaller TickLet may leave enough room. The message never covers what is beside the gap.
        check("full title bar", &[TailForm::Right, TailForm::Left, TailForm::Flap]);
        let at = d.win.tail_at.get();
        assert!(at.y > shape(d).y + 2 || (at.x >= WINDOW.x + 500 && at.x + at.w <= WINDOW.x + 625), "{at:?}");
        front(d, WINDOW, light(&[(500, 545)]));
        // It needs a moment to become so small.
        d.run(3 * SECOND);
        assert!(sits(d));
        check("small gap", &[TailForm::Flap]);
        d.open_settings();
        d.run(SECOND);
        check("settings", &[TailForm::Flap]);
        d.close_settings();
        d.win.taskbar.replace(taskbar(&[(900, 1500)]));
        d.app().snap.set_taskbar(true);
        let r = shape(d);
        d.drag((1200 - r.x, 1056 - r.y - r.h / 2));
        d.run(SECOND);
        assert!(sits(d) && shape(d).y > 1000);
        check("taskbar", &beside);
        d.drag((-600, -700));
        d.run(SECOND);
        d.win.taskbar.take();
    }
});

scenario!(its_message_waits_until_ticklet_has_arrived, closed |d| {
    d.prepare(|s| {
        (s.usage.on, s.health.on) = (true, true);
        s.turn_alert(Alert::Spent, true);
        s.alerts.of_mut(Alert::Spent).way = Way::TickLet;
    });
    d.open();
    d.win.animated.set(true);
    d.news(News::Usage(Report::Pill { secs: 4800, window: d.win.others().0 as isize }));
    d.win.show_other(WINDOW, bar(&[(300, 1000)]));
    d.news(News::Front(d.win.others().0 as isize));
    let mut was_away = false;
    for _ in 0..200 {
        d.run(Duration::from_millis(10));
        was_away |= d.win.tail_away.get();
    }
    assert!(was_away && !d.win.tail_away.get() && sits(d));
    is_whole(d, "after its way");
});

// ---- With the settings window ----

scenario!(a_message_of_the_settings_window_does_not_make_it_faint, |d| {
    d.open_settings();
    let r = shape(d);
    d.win.mouse.set((r.x - 20, r.y + 10));
    d.win.idle.set(Duration::ZERO);
    d.run(3 * SECOND);
    assert!(!d.app().stage.body.ui.get_faint());
});

scenario!(what_is_said_appears_where_the_user_is, |d| {
    let app = d.app();
    let own = shape(d);
    assert_eq!(app.stage.where_to_speak(), own);
    d.open_settings();
    let bottom = app.stage.where_to_speak();
    assert!(bottom.y > 700 && bottom.x == 530, "at the settings window: {bottom:?}");
    d.win.show_other(WINDOW, None);
    assert_eq!(app.stage.where_to_speak(), own, "the settings window is behind another one");
});

// ---- The taskbar ----

fn taskbar(free: &[(i32, i32)]) -> Option<Bar> {
    Some(Bar { width: 1920, top: 0, height: 48, free: free.to_vec(), dark: None })
}

scenario!(it_sits_in_the_taskbar_and_outlives_explorer, |d| {
    d.win.taskbar.replace(taskbar(&[(900, 1500)]));
    let r = shape(d);
    d.drag((1200 - r.x, 1056 - r.y - r.h / 2));
    d.run(SECOND);
    let there = shape(d);
    assert!(sits(d) && is_inside(there, Rect::new(900, 1032, 600, 48)), "{there:?}");
    assert_eq!(d.kept().snap.place, Place::Taskbar);
    front(d, WINDOW, bar(&[(300, 1000)]));
    assert_eq!(shape(d), there, "the title bars are not meant");
    d.close();
    d.open();
    d.run(SECOND);
    assert_eq!((sits(d), shape(d)), (true, there), "also after the next start");
    // New icons take its room.
    d.win.taskbar.replace(taskbar(&[(1300, 1320)]));
    d.run(4 * SECOND);
    assert!(!sits(d));
    d.win.taskbar.replace(taskbar(&[(900, 1500)]));
    d.run(4 * SECOND);
    assert!(sits(d));
    // Explorer ends, and starts again.
    let id = d.win.bar.0 as isize;
    d.win.taskbar.take();
    d.news(News::Gone(id));
    d.run(4 * SECOND);
    assert!(!sits(d) && is_inside(shape(d), FILM));
    d.win.taskbar.replace(taskbar(&[(900, 1500)]));
    d.run(4 * SECOND);
    assert!(sits(d));
    d.app().snap.set_taskbar(false);
    d.run(SECOND);
    assert_eq!((sits(d), d.kept().snap.place), (false, Place::Free));
    assert!(is_inside(shape(d), Rect::new(0, 0, 1920, 1032)), "{:?}", shape(d));
});

scenario!(a_screenshot_does_not_lift_it_out_of_the_taskbar, |d| {
    d.win.taskbar.replace(taskbar(&[(900, 1500)]));
    let r = shape(d);
    d.drag((1200 - r.x, 1056 - r.y - r.h / 2));
    d.run(SECOND);
    let there = shape(d);
    d.win.frozen.set(true);
    front(d, FILM, None);
    d.run(5 * SECOND);
    assert_eq!((sits(d), shape(d)), (true, there));
    d.win.frozen.set(false);
    front(d, FILM, None);
    d.run(SECOND);
    assert!(!sits(d), "a film is something else");
});

scenario!(a_larger_ticklet_is_whole_and_at_its_place_at_once, |d| {
    let app = d.app();
    let body = &app.stage.body;
    let right_of_window = |size: f32| (218.0 * if size <= 1.0 { 1.0 } else if size <= 1.5 { 1.5 } else { 2.0 } * body.scale()).round() as i32;
    let right = body.shape().x + body.shape().w;
    for percent in [100, 105, 160, 95] {
        app.hand.resize(percent);
        // The window library gives the window its new size only later.
        let (r, side) = (body.shape(), body.px(body.ui.get_side()));
        assert_eq!(r.x + r.w, right, "{percent}");
        assert_eq!(body.window_spot(r).0 + right_of_window(percent as f32 / 100.0), right + side, "{percent}");
    }
});

scenario!(in_the_taskbar_it_stays_below_a_break_and_a_frozen_screen, |d| {
    d.win.taskbar.replace(taskbar(&[(900, 1500)]));
    let r = shape(d);
    d.drag((1200 - r.x, 1056 - r.y - r.h / 2));
    d.run(SECOND);
    assert!(sits(d));
    d.click((false, false));
    // The time gets shorter and longer, so it takes its seat anew each time. Something may cover the taskbar meanwhile.
    d.win.raised.set(0);
    for secs in [36_000, 600, 3 * 3600] {
        d.app().timing.set_length(secs);
        d.run(5 * SECOND);
    }
    assert!(sits(d));
    assert_eq!(d.win.raised.get(), 0);
});

scenario!(in_the_taskbar_it_belongs_to_it_so_that_start_does_not_cover_it, |d| {
    let into_taskbar = || {
        let r = shape(d);
        d.drag((1200 - r.x, 1056 - r.y - r.h / 2));
        d.run(SECOND);
        assert!(sits(d) && d.win.in_taskbar.get());
    };
    assert!(!d.win.in_taskbar.get(), "it floats");
    d.win.taskbar.replace(taskbar(&[(900, 1500)]));
    into_taskbar();
    // A film covers the taskbar, but not the widget.
    front(d, FILM, None);
    assert!(!sits(d) && !d.win.in_taskbar.get());
    front(d, WINDOW, None);
    d.run(4 * SECOND);
    assert!(sits(d) && d.win.in_taskbar.get());
    // Windows lets nothing out of the taskbar while Start is open.
    d.win.taskbar_lifted.set(true);
    d.drag((0, -500));
    d.run(SECOND);
    assert!(!sits(d) && d.win.in_taskbar.get());
    d.win.taskbar_lifted.set(false);
    d.run(SECOND);
    assert!(!sits(d) && !d.win.in_taskbar.get(), "taken out by hand");
    into_taskbar();
    // No room any more, and room again.
    d.win.taskbar.replace(taskbar(&[(1300, 1320)]));
    d.run(4 * SECOND);
    assert!(!sits(d) && !d.win.in_taskbar.get());
    d.win.taskbar.replace(taskbar(&[(900, 1500)]));
    d.run(4 * SECOND);
    assert!(sits(d) && d.win.in_taskbar.get());
    d.app().snap.set_taskbar(false);
    d.run(SECOND);
    assert!(!sits(d) && !d.win.in_taskbar.get());
});

scenario!(it_follows_the_window_in_front_if_the_user_wants_it, |d| {
    d.app().snap.set_title_bar(false);
    d.news(News::Hotkey(-1));
    d.app().snap.toggle_follow();
    assert_eq!(d.said(), "Turn on Snap to title bar first");
    d.app().snap.set_title_bar(true);
    let was = d.kept().snap.follow;
    d.app().snap.toggle_follow();
    d.app().snap.toggle_follow();
    assert_eq!(d.kept().snap.follow, was);
    front(d, WINDOW, bar(&[(300, 1000)]));
    assert!(sits(d));
    // The window becomes wider, so its buttons are elsewhere.
    d.win.show_other(Rect { w: 1500, ..WINDOW }, Some(Bar { width: 1500, top: 0, height: 32, free: vec![(300, 1300)], dark: None }));
    d.news(News::Moved(d.win.others().0 as isize));
    d.run(SECOND);
    let r = shape(d);
    assert!(r.x + r.w <= 200 + 1300, "{r:?}");
    // A film in the same window, and back.
    front(d, FILM, None);
    assert!(!sits(d));
    d.app().hand.switch_shape();
    front(d, WINDOW, bar(&[(300, 1000)]));
    d.run(SECOND);
    assert!(sits(d));
});

// ---- Full screen ----

scenario!(over_a_film_it_is_faint_and_comes_back, |d| {
    let before = shape(d);
    front(d, FILM, None);
    assert!(d.app().stage.sight.is_full() && d.app().stage.body.ui.get_still());
    assert!(is_inside(shape(d), FILM));
    d.app().stage.say("Nothing may pop up over a film");
    assert_eq!(d.said(), "");
    d.win.other.take();
    d.run(SECOND);
    assert!(!d.app().stage.sight.is_full());
    assert_eq!(shape(d), before);
});

scenario!(the_question_about_full_screen_is_asked_once, |d| {
    d.click((false, false));
    front(d, FILM, None);
    assert_eq!(d.card_name(), "Only notify me when time is up?");
    d.answer_card(true);
    assert!(d.win.concealed.get(), "out of sight until time is up");
    assert_eq!(d.kept().away.full, WhenFull::Notify);
    d.win.other.take();
    d.run(SECOND);
    assert!(!d.win.concealed.get());
    front(d, FILM, None);
    assert!(d.card().is_none());
});

scenario!(time_is_up_during_a_film, closed |d| {
    d.prepare(|s| (s.away.full, s.away.asked, s.duration_secs) = (WhenFull::Notify, true, 60));
    d.open();
    d.click((false, false));
    front(d, FILM, None);
    assert!(d.win.concealed.get());
    d.run(MINUTE);
    assert_eq!((d.card_name(), d.win.rung.get(), d.win.concealed.get()), ("Time is up: 1 min timer".into(), 1, true));
    d.answer_card(true);
    assert_eq!(d.state(), State::Running, "again");
    d.run(MINUTE + SECOND);
    d.run(13 * SECOND);
    assert!(d.card().is_none(), "and it leaves by itself");
});

scenario!(without_a_sound_the_widget_itself_shows_that_time_is_up, closed |d| {
    d.prepare(|s| {
        (s.away.full, s.away.asked, s.duration_secs, s.alert_secs) = (WhenFull::Notify, true, 60, 10);
        s.alerts.of_mut(Alert::TimeUp).sound = None;
    });
    d.open();
    d.click((false, false));
    front(d, FILM, None);
    d.run(MINUTE);
    assert_eq!((d.state(), d.win.concealed.get()), (State::TimeUp, false));
});

scenario!(each_film_has_its_own_place_for_the_widget, |d| {
    front(d, FILM, None);
    let first = shape(d);
    d.drag((-600, 300));
    let there = shape(d);
    assert_ne!(first, there);
    d.win.other.take();
    d.run(SECOND);
    let home = shape(d);
    assert_ne!(home, there, "at home nothing has changed");
    front(d, FILM, None);
    assert_eq!(shape(d), there);
});

scenario!(places_over_films_are_kept_only_if_wanted_and_can_be_forgotten, |d| {
    d.win.no_lists.set(true);
    d.app().snap.set_remember_places(false);
    front(d, FILM, None);
    d.drag((-600, 300));
    assert!(d.app().stage.sight.is_full() && d.kept().away.spots.is_empty());
    d.app().snap.set_remember_places(true);
    d.drag((100, 50));
    assert_eq!(d.kept().away.spots.len(), 1);
    d.app().snap.set_remember_places(false);
    assert!(d.kept().away.spots.is_empty());
    d.app().snap.set_remember_places(true);
    d.drag((-100, 50));
    d.open_settings();
    d.live(|l| l.invoke_open_snap_apps(true));
    assert_eq!(d.live(|l| (l.get_snap_apps().row_count(), l.get_snap_known())), (1, 1));
    assert_eq!(d.live(|l| l.get_snap_apps().row_data(0).unwrap().place), "In full screen");
    d.live(|l| l.invoke_forget_snap_app(0));
    assert_eq!(d.live(|l| (l.get_snap_apps().row_count(), l.get_snap_known())), (0, 0));
    assert!(d.kept().away.spots.is_empty());
});

scenario!(full_screen_has_a_choice_of_its_own, |d| {
    d.app().away.turn(false);
    front(d, FILM, None);
    assert!(d.app().stage.sight.is_full(), "the other switch is about work beside the widget");
    d.win.mouse.set((shape(d).x - 20, shape(d).y + 10));
    d.win.other.take();
    d.run(3 * SECOND);
    assert!(!d.app().stage.body.ui.get_faint(), "and that one is off");
    d.app().away.set_when_full(WhenFull::Notify);
    front(d, FILM, None);
    d.click((false, false));
    d.run(SECOND);
    assert!(d.win.concealed.get());
});

scenario!(an_editor_in_full_screen_keeps_it_in_its_title_bar, |d| {
    front(d, WINDOW, bar(&[(300, 1000)]));
    assert!(sits(d));
    let wide = |free: &[(i32, i32)], height| Some(Bar { width: 1920, top: 0, height, free: free.to_vec(), dark: None });
    front(d, FILM, wide(&[(300, 1700)], 32));
    d.run(4 * SECOND);
    assert!(sits(d) && !d.app().stage.sight.is_full());
    assert!(is_inside(shape(d), Rect::new(300, 0, 1400, 32)), "{:?}", shape(d));
    // Its bar goes away, too, and comes back with the window.
    d.win.show_other(FILM, None);
    d.run(4 * SECOND);
    assert!(!sits(d) && d.app().stage.sight.is_full());
    front(d, WINDOW, bar(&[(300, 1000)]));
    d.run(SECOND);
    assert!(sits(d) && !d.app().stage.sight.is_full());
    // No room there, or something else at the top: as over every film.
    for full in [wide(&[], 32), wide(&[(300, 1700)], 60)] {
        front(d, FILM, full);
        d.run(4 * SECOND);
        assert!(!sits(d) && d.app().stage.sight.is_full());
        front(d, WINDOW, bar(&[(300, 1000)]));
        d.run(SECOND);
        assert!(sits(d));
    }
    // Notify only is stronger.
    d.app().away.set_when_full(WhenFull::Notify);
    front(d, FILM, wide(&[(300, 1700)], 32));
    d.run(4 * SECOND);
    assert!(!sits(d) && d.app().stage.sight.is_full());
});

scenario!(showing_it_normally_ends_everything_about_full_screen, |d| {
    d.click((false, false));
    front(d, FILM, None);
    d.app().away.set_when_full(WhenFull::Normal);
    d.run(SECOND);
    assert!(!d.app().stage.sight.is_full() && d.card().is_none() && !d.win.concealed.get());
    front(d, FILM, None);
    assert!(!d.app().stage.sight.is_full());
});

scenario!(work_beside_the_widget_makes_it_faint, |d| {
    let r = shape(d);
    d.win.mouse.set((r.x - 20, r.y + 10));
    d.run(3 * SECOND);
    assert!(d.app().stage.body.ui.get_faint());
    d.win.mouse.set((200, 900));
    d.run(6 * SECOND);
    assert!(!d.app().stage.body.ui.get_faint());
    d.win.mouse.set((r.x + 10, r.y + 10));
    d.run(3 * SECOND);
    assert!(!d.app().stage.body.ui.get_faint(), "on the widget is not beside it");
});

scenario!(it_stays_faint_while_the_text_runs_under_it, |d| {
    let r = shape(d);
    let faint = || d.app().stage.body.ui.get_faint();
    d.win.caret.set(Some((r.x - 20, r.y + 10)));
    d.run(3 * SECOND);
    assert!(faint());
    d.win.caret.set(Some((r.x + r.w / 2, r.y + r.h / 2)));
    d.run(3 * SECOND);
    assert!(faint(), "the text cursor is behind it now");
    d.win.mouse.set((r.x + 10, r.y + 10));
    d.run(3 * SECOND);
    assert!(!faint(), "the mouse on it wants to use it");
    d.win.mouse.set((200, 900));
    d.run(3 * SECOND);
    assert!(faint());
    d.win.caret.set(Some((300, 900)));
    d.run(3 * SECOND);
    assert!(!faint());
});

/// The user writes beside the widget for a while, and then stops.
fn work_beside(d: &Desk) {
    let r = shape(d);
    d.win.idle.set(Duration::ZERO);
    d.win.mouse.set((r.x - 20, r.y + 10));
    d.run(30 * SECOND);
    d.win.mouse.set((900, 900));
    d.run(SECOND);
    d.win.idle.set(4 * SECOND);
    d.run(5 * SECOND);
}

/// It floats over the text of the other app, which has this bar.
fn over_the_text(d: &Desk, frame: Rect, bar: Option<Bar>) -> Rect {
    d.prepare(|s| (s.away.floating, s.snap.place) = (WhenFloating::FadeAndMove, Place::Free));
    d.open();
    front(d, frame, bar);
    d.drag((-900, 400));
    d.app().away.sync();
    shape(d)
}

scenario!(it_goes_up_into_the_title_bar_and_comes_down_again, closed |d| {
    over_the_text(d, WINDOW, bar(&[(300, 1000)]));
    // Its own place in this window was chosen by hand just now, so another window comes.
    d.win.show_next(WINDOW, bar(&[(300, 1000)]));
    front(d, WINDOW, bar(&[(300, 1000)]));
    work_beside(d);
    d.run(SECOND);
    assert!(sits(d) && is_inside(shape(d), Rect::new(500, 100, 700, 32)), "{:?}", shape(d));
    assert_eq!(d.kept().snap.place, Place::Free, "it is there only for now");
    d.win.show_next(WINDOW, None);
    front(d, WINDOW, None);
    assert!(!sits(d) && !is_inside(shape(d), Rect::new(500, 100, 700, 32)), "{:?}", shape(d));
});

scenario!(without_room_in_the_title_bar_it_goes_beside_the_window, closed |d| {
    over_the_text(d, WINDOW, None);
    d.win.show_next(WINDOW, None);
    front(d, WINDOW, None);
    work_beside(d);
    d.run(SECOND);
    let there = shape(d);
    assert!(!sits(d) && is_inside(there, FILM) && there.x >= WINDOW.x + WINDOW.w, "{there:?}");
    work_beside(d);
    d.run(SECOND);
    assert_eq!(shape(d), there, "once for each window");
    d.app().hand.switch_shape();
    assert_eq!(d.kept().shape, Shape::Disc);
});

scenario!(over_a_maximised_window_it_goes_to_the_far_corner, closed |d| {
    let whole = Rect { h: 1032, ..FILM };
    let r = over_the_text(d, whole, None);
    d.win.show_next(whole, None);
    front(d, whole, None);
    work_beside(d);
    d.run(SECOND);
    let there = shape(d);
    let near = |a: i32, b: i32| (a - b).abs() <= 24;
    assert!(there != r && (near(there.x, 0) || near(there.x + there.w, 1920)), "{there:?}");
    assert!(near(there.y, 0) || near(there.y + there.h, 1032), "{there:?}");
});

scenario!(the_user_chooses_which_ways_it_moves, closed |d| {
    over_the_text(d, WINDOW, bar(&[(300, 1000)]));
    d.app().away.set_way(0, false);
    d.win.show_next(WINDOW, bar(&[(300, 1000)]));
    front(d, WINDOW, bar(&[(300, 1000)]));
    work_beside(d);
    d.run(SECOND);
    assert!(!sits(d) && shape(d).x >= WINDOW.x + WINDOW.w, "beside it, though the title bar is free: {:?}", shape(d));
});

// ---- How free space is found ----

scenario!(an_app_is_asked_and_nothing_else, |d| {
    front(d, WINDOW, bar(&[(300, 1000)]));
    d.run(10 * SECOND);
    assert!(sits(d) && d.win.ways.borrow().iter().all(|w| *w == Level::Ask || *w == Level::Positions));
    assert!(!d.win.ways.borrow().contains(&Level::Picture));
    assert!(d.kept().snap.levels.is_empty(), "nobody has decided anything");
});

scenario!(its_text_suits_the_title_bar_below_it, closed |d| {
    d.prepare(|s| s.theme = Theme::Light);
    d.open();
    let dark = || d.app().stage.body.ui.get_dark();
    front(d, WINDOW, bar(&[(300, 1000)]));
    assert!(sits(d) && dark(), "a light TickLet in a dark title bar");
    d.win.light_titles.set(true);
    d.run(4 * SECOND);
    assert!(!dark(), "the app has changed its theme");
    d.win.light_titles.set(false);
    d.drag((0, 300));
    assert!(!sits(d) && !dark(), "floating, it has its own body and its own theme");
});

fn level(d: &Desk) -> Option<Level> {
    d.kept().snap.levels.get("editor.exe").copied()
}

/// The answers to "Fits here?" as they are given: the way that is used then, and whether TickLet sits.
fn no(d: &Desk) -> (Option<Level>, bool) {
    d.app().snap.does_not_fit();
    d.run(2 * SECOND);
    (level(d), sits(d))
}

/// Lets TickLet float over the title bar of WINDOW.
fn drop_on_bar(d: &Desk) {
    let r = shape(d);
    d.drag((900 - r.x - r.w / 2, 116 - r.y - r.h / 2));
    d.run(2 * SECOND);
}

scenario!(no_goes_one_step_up_also_where_only_asking_is_allowed, closed |d| {
    d.prepare(|s| s.snap.finding = Finding::AskOnly);
    d.open();
    front(d, WINDOW, bar(&[(300, 1000)]));
    d.win.finds.borrow_mut().insert(Level::Positions, vec![(300, 700)]);
    d.win.finds.borrow_mut().insert(Level::Picture, vec![(300, 500)]);
    assert_eq!(no(d), (Some(Level::Positions), true));
    assert_eq!(steps(d), Some((0, 1, false)));
    no(d);
    assert_eq!(d.card_name(), "Look at a small picture here?");
    d.answer_card(true);
    d.run(SECOND);
    assert_eq!((level(d), sits(d), steps(d)), (Some(Level::Picture), true, Some((1, 2, false))));
    assert_eq!(no(d), (Some(Level::Hand), false));
    assert_eq!(steps(d), Some((2, 3, false)));
});

scenario!(no_works_where_it_floats_over_a_title_bar_too, closed |d| {
    d.prepare(|s| s.snap.finding = Finding::AskOnly);
    d.open();
    // Asked, this app says nothing. Its positions tell what is free.
    d.win.answers.set(Level::Positions);
    front(d, WINDOW, bar(&[(300, 700)]));
    drop_on_bar(d);
    assert!(!sits(d));
    assert_eq!(no(d), (Some(Level::Positions), true));
    assert_eq!((steps(d), d.kept().snap.place), (Some((0, 1, false)), Place::TitleBar));
});

scenario!(after_by_hand_no_begins_again_with_the_first_way, |d| {
    d.app().stage.saved.set(|s| s.snap.pictures = Some(false));
    front(d, WINDOW, bar(&[(300, 1000)]));
    assert_eq!(no(d), (Some(Level::Hand), false), "no other way finds another place");
    d.win.finds.borrow_mut().insert(Level::Ask, vec![(300, 600)]);
    drop_on_bar(d);
    d.app().snap.choose(&["editor.exe".into()], countlet_core::settings::Choice::Way(Level::Hand));
    d.run(SECOND);
    let r = shape(d);
    d.drag((0, 300));
    d.drag((0, r.y - shape(d).y));
    d.run(SECOND);
    assert_eq!(no(d), (Some(Level::Ask), true));
    assert_eq!(steps(d), Some((3, 0, false)));
});

/// What the message about the steps says: from, to, and whether it fits.
fn steps(d: &Desk) -> Option<(i32, i32, bool)> {
    let n = d.win.message.borrow().upgrade()?.get_note();
    (!n.app.is_empty()).then_some((n.from, n.to, n.fits))
}

scenario!(no_goes_one_step_further_until_it_floats, |d| {
    front(d, WINDOW, bar(&[(300, 1000)]));
    let first = shape(d);
    d.win.finds.borrow_mut().insert(Level::Positions, vec![(300, 700)]);
    d.win.finds.borrow_mut().insert(Level::Picture, vec![(300, 500)]);
    let snap = d.app().snap.clone();
    snap.does_not_fit();
    d.run(SECOND);
    let second = shape(d);
    assert_eq!((sits(d), level(d), steps(d)), (true, Some(Level::Positions), Some((0, 1, false))));
    assert!(second.x + second.w < first.x, "it can be seen: {second:?}");
    snap.does_not_fit();
    d.run(SECOND);
    assert_eq!((d.card_name().as_str(), level(d)), ("Look at a small picture here?", Some(Level::Positions)), "the user is asked before the first picture");
    d.answer_card(true);
    d.run(SECOND);
    assert_eq!((sits(d), level(d), steps(d)), (true, Some(Level::Picture), Some((1, 2, false))));
    assert!(shape(d).x < second.x && d.kept().snap.pictures == Some(true));
    snap.does_not_fit();
    d.run(5 * SECOND);
    assert_eq!((sits(d), level(d), steps(d)), (false, Some(Level::Hand), Some((2, 3, false))));
    // The user puts it there, and there it stays.
    let r = shape(d);
    d.drag((900 - r.x, 116 - (r.y + r.h / 2)));
    d.run(SECOND);
    let there = shape(d);
    assert!(sits(d));
    front(d, Rect { x: 260, ..WINDOW }, None);
    d.run(5 * SECOND);
    assert_eq!((sits(d), shape(d).x - there.x), (true, 60), "also when nothing can be found");
});

scenario!(a_way_that_changes_nothing_is_skipped, |d| {
    d.app().stage.saved.set(|s| s.snap.pictures = Some(true));
    let floating = shape(d);
    front(d, WINDOW, bar(&[(300, 1000)]));
    let first = shape(d);
    d.win.finds.borrow_mut().insert(Level::Picture, vec![(300, 700)]);
    d.app().snap.does_not_fit();
    d.run(SECOND);
    assert_eq!((level(d), steps(d)), (Some(Level::Picture), Some((0, 2, false))), "positions say the same as before");
    assert!(sits(d) && shape(d).x < first.x);
    // Nothing is found any more, so it floats at once.
    d.win.finds.borrow_mut().insert(Level::Picture, vec![(300, 1000)]);
    d.app().snap.does_not_fit();
    d.run(SECOND);
    assert_eq!((sits(d), level(d)), (false, Some(Level::Hand)));
    assert_eq!((shape(d).x, shape(d).y), (floating.x, floating.y), "not on the spot that was wrong");
});

scenario!(picking_it_up_ends_the_search_for_a_better_place, |d| {
    front(d, WINDOW, bar(&[(300, 1000)]));
    d.app().snap.does_not_fit();
    d.app().snap.lift();
    d.app().snap.allow_pictures(None);
    d.run(5 * SECOND);
    assert_ne!(level(d), Some(Level::Hand));
});

scenario!(without_an_answer_it_floats_and_no_picture_is_taken, |d| {
    d.win.class.set("Chrome_WidgetWin_1");
    front(d, WINDOW, bar(&[(300, 1000)]));
    d.app().snap.does_not_fit();
    assert!(!d.card_name().is_empty(), "a browser is not asked for positions");
    d.app().snap.allow_pictures(None);
    d.run(5 * SECOND);
    assert_eq!((sits(d), d.kept().snap.pictures), (false, None));
    let ways = d.win.ways.borrow().clone();
    assert!(!ways.contains(&Level::Picture) && !ways.contains(&Level::Positions), "{ways:?}");
});

scenario!(yes_remembers_the_way_and_the_place, |d| {
    d.win.answers.set(Level::Positions);
    front(d, WINDOW, bar(&[(300, 1000)]));
    assert!(sits(d));
    d.app().snap.fits();
    let s = d.kept().snap;
    assert_eq!((s.levels.get("editor.exe"), s.spots.contains_key("editor.exe")), (Some(&Level::Positions), true));
});

scenario!(a_drop_alone_never_changes_the_way_to_by_hand, |d| {
    front(d, WINDOW, None);
    assert!(!sits(d));
    let r = shape(d);
    d.drag((900 - r.x, 116 - (r.y + r.h / 2)));
    d.run(SECOND);
    assert!(!sits(d) && level(d).is_none(), "the user has only moved it");
    d.app().snap.fits();
    d.run(SECOND);
    assert!(sits(d) && level(d) == Some(Level::Hand), "now they have said it");
});

scenario!(another_way_for_an_app_counts_at_once, |d| {
    use countlet_core::settings::Choice;
    d.win.finds.borrow_mut().insert(Level::Positions, vec![(300, 700)]);
    front(d, WINDOW, bar(&[(300, 1000)]));
    let first = shape(d);
    d.app().snap.choose(&["editor.exe".into()], Choice::Way(Level::Positions));
    d.run(SECOND);
    let second = shape(d);
    assert!(sits(d) && second.x + second.w <= WINDOW.x + 700, "{first:?} {second:?}");
    d.app().snap.choose(&["editor.exe".into()], Choice::Way(Level::Ask));
    d.run(SECOND);
    assert_eq!(shape(d), first);
});

scenario!(an_app_is_never_listed_twice, |d| {
    use countlet_core::settings::Choice;
    d.win.no_lists.set(true);
    d.open_settings();
    d.app().tracking.known.apps.replace(vec![AppRow { app: KnownApp { exe: "paint.exe".into(), name: "Paint".into() }, recorded: true }]);
    d.live(|l| l.invoke_open_snap_apps(true));
    let names = |d: &Desk| d.live(|l| l.get_snap_apps().iter().map(|r| (r.name.to_string(), r.choice)).collect::<Vec<_>>());
    let paint = |c| vec![("Paint".to_string(), c)];
    d.live(|l| l.invoke_pick_snap_app(0));
    d.live(|l| l.invoke_choose_snap_app(0, 2));
    assert_eq!(names(d), paint(2));
    // TickLet comes into it, and CountLet knows now which program that is.
    d.app().stage.saved.set(|s| s.snap.choose("paint.exe#1f3a9c02", Choice::Way(Level::Ask)));
    assert_eq!((names(d), d.live(|l| l.get_snap_picked())), (paint(1), 1));
    d.live(|l| l.invoke_choose_snap_app(0, 5));
    assert_eq!(names(d), paint(5), "and what is chosen counts at once");
    d.live(|l| l.invoke_choose_snap_apps(0));
    assert_eq!(names(d), paint(0));
});

scenario!(new_tabs_make_it_slide_then_shrink_then_float, |d| {
    front(d, WINDOW, bar(&[(300, 1000)]));
    let first = shape(d);
    // The tabs reach its place, and there is room left of them.
    d.win.show_other(WINDOW, bar(&[(300, 960)]));
    d.run(4 * SECOND);
    let second = shape(d);
    assert!(sits(d) && second.w == first.w && second.x < first.x && first.x - second.x < 60, "{first:?} {second:?}");
    // Just enough for the disc, and not a pixel more than that.
    let least = second.h + 4;
    d.win.show_other(WINDOW, bar(&[(1000 - least, 1000)]));
    d.run(4 * SECOND);
    assert!(sits(d) && shape(d).w == shape(d).h, "{:?}", shape(d));
    // It can also be put there.
    d.drag((0, 300));
    assert!(!sits(d));
    let r = shape(d);
    d.drag((1180 - r.x - r.w / 2, 116 - (r.y + r.h / 2)));
    d.run(SECOND);
    assert!(sits(d), "{:?}", shape(d));
    // Nothing is free any more. It does not stay on a tab.
    d.win.show_other(WINDOW, None);
    d.win.full_bar.set(true);
    d.run(4 * SECOND);
    assert!(!sits(d));
    d.win.full_bar.set(false);
    d.win.show_other(WINDOW, bar(&[(300, 1000)]));
    d.run(4 * SECOND);
    assert!(sits(d), "without another window in between");
});

scenario!(in_a_full_bar_the_user_can_say_that_it_fits, |d| {
    d.win.full_bar.set(true);
    front(d, WINDOW, None);
    assert!(!sits(d));
    let r = shape(d);
    d.drag((900 - r.x, 116 - (r.y + r.h / 2)));
    d.run(SECOND);
    assert!(!sits(d) && level(d).is_none(), "a full bar is no reason to change the way of this app");
    let floating = shape(d);
    d.app().snap.fits();
    d.run(4 * SECOND);
    assert_eq!((sits(d), level(d), d.kept().snap.place), (true, Some(Level::Hand), Place::TitleBar));
    let there = shape(d);
    assert!((there.x + there.w / 2 - floating.x - floating.w / 2).abs() <= 1, "its middle stays: {floating:?} {there:?}");
    // Somewhere else it is no question.
    d.drag((0, 300));
    d.app().snap.fits();
    d.run(SECOND);
    assert!(!sits(d));
});

scenario!(only_by_hand_means_only_by_hand, closed |d| {
    d.prepare(|s| s.snap.finding = Finding::ByHand);
    d.open();
    front(d, WINDOW, bar(&[(300, 1000)]));
    d.run(5 * SECOND);
    assert!(!sits(d) && d.win.ways.borrow().iter().all(|w| *w == Level::Hand));
});

scenario!(pictures_are_used_only_after_the_note_was_read, |d| {
    d.open_settings();
    d.live(|l| l.invoke_set_finding(3));
    assert!(d.live(|l| l.get_explaining()) && d.kept().snap.finding == Finding::WithPositions);
    d.live(|l| l.invoke_explained(false));
    assert!(!d.live(|l| l.get_explaining()) && d.kept().snap.finding == Finding::WithPositions);
    d.live(|l| l.invoke_set_finding(3));
    d.live(|l| l.invoke_explained(true));
    assert_eq!(d.kept().snap.finding, Finding::WithPicture);
    d.live(|l| l.invoke_set_finding(1));
    assert_eq!((d.kept().snap.finding, d.live(|l| l.get_finding())), (Finding::AskOnly, 1));
    // A note that is only read changes nothing.
    d.live(|l| l.invoke_explain(3));
    d.live(|l| l.invoke_explained(true));
    assert_eq!(d.kept().snap.finding, Finding::AskOnly);
});

scenario!(remembered_apps_are_listed_and_can_be_forgotten, |d| {
    d.win.no_lists.set(true);
    front(d, WINDOW, bar(&[(300, 1000)]));
    d.app().snap.fits();
    d.open_settings();
    d.live(|l| l.invoke_open_snap_apps(true));
    let row = |d: &Desk, i| d.live(|l| l.get_snap_apps().row_data(i));
    let first = row(d, 0).unwrap();
    assert_eq!((first.choice, first.place.as_str(), row(d, 1).is_none()), (1, "Your place", true));
    d.live(|l| l.invoke_forget_snap_app(0));
    assert_eq!((d.live(|l| (l.get_snap_apps().row_count(), l.get_snap_known())), d.kept().snap.known().len()), ((0, 0), 0));
    d.app().snap.fits();
    d.live(|l| l.invoke_forget_snap_apps());
    assert!(d.kept().snap.known().is_empty());
    d.live(|l| l.invoke_set_remember_places(false));
    d.app().snap.fits();
    assert!(d.kept().snap.spots.is_empty() && !d.kept().snap.remember_places);
});

scenario!(the_way_can_be_chosen_for_one_app_for_some_and_for_all, |d| {
    use countlet_core::settings::Choice;
    d.win.no_lists.set(true);
    front(d, WINDOW, bar(&[(300, 1000)]));
    assert!(sits(d));
    d.app().stage.saved.set(|s| ["editor.exe", "b.exe", "c.exe"].iter().for_each(|a| s.snap.choose(a, Choice::Way(Level::Ask))));
    d.open_settings();
    d.live(|l| l.invoke_open_snap_apps(true));
    let choices = |d: &Desk| d.live(|l| l.get_snap_apps().iter().map(|r| (r.name.to_string(), r.choice)).collect::<Vec<_>>());
    let groups = |d: &Desk| d.live(|l| l.get_snap_groups().iter().collect::<Vec<_>>());
    let all = |b, c, e| vec![("b".to_string(), b), ("c".to_string(), c), ("editor".to_string(), e)];
    // Apps that were used are there too, but not CountLet itself, where TickLet never sits.
    let used = |exe: &str| AppRow { app: KnownApp { exe: exe.into(), name: exe.replace(".exe", "") }, recorded: true };
    d.news(News::Usage(Report::Apps(vec![used("CountLet.exe"), used("desktop"), used("d.exe")])));
    assert_eq!(choices(d).iter().map(|c| c.0.as_str()).collect::<Vec<_>>(), ["b", "c", "d", "editor"]);
    d.news(News::Usage(Report::Apps(vec![])));
    assert_eq!((choices(d), groups(d)), (all(1, 1, 1), vec![3, 0, 3, 0, 0, 0, 0]));
    // One.
    d.live(|l| l.invoke_choose_snap_app(2, 5));
    d.run(SECOND);
    assert_eq!((choices(d), sits(d)), (all(1, 1, 5), false), "it leaves at once");
    d.live(|l| l.invoke_choose_snap_app(2, 0));
    assert_eq!(choices(d), all(1, 1, 0), "it stays in the list while that is open");
    // Some.
    d.live(|l| l.invoke_pick_snap_app(0));
    d.live(|l| l.invoke_pick_snap_app(1));
    d.live(|l| l.invoke_choose_snap_apps(2));
    assert_eq!((choices(d), d.live(|l| l.get_snap_picked())), (all(2, 2, 0), 2));
    // A group.
    d.live(|l| l.invoke_show_snap_group(3));
    assert_eq!((choices(d).len(), d.live(|l| (l.get_snap_group(), l.get_snap_picked()))), (2, (3, 0)));
    d.live(|l| l.invoke_pick_snap_apps(true));
    d.live(|l| l.invoke_choose_snap_apps(4));
    d.live(|l| l.invoke_show_snap_group(0));
    assert_eq!(choices(d), all(4, 4, 0));
    // A picture only with consent.
    d.live(|l| l.invoke_pick_snap_apps(true));
    d.live(|l| l.invoke_choose_snap_apps(3));
    assert!(d.live(|l| l.get_explaining()) && choices(d) == all(4, 4, 0));
    d.live(|l| l.invoke_explained(false));
    assert_eq!((choices(d), d.kept().snap.pictures), (all(4, 4, 0), None));
    d.live(|l| l.invoke_choose_snap_apps(3));
    d.live(|l| l.invoke_explained(true));
    assert_eq!((choices(d), d.kept().snap.pictures), (all(3, 3, 3), Some(true)));
    d.live(|l| l.invoke_forget_picked_snap_apps());
    assert_eq!((choices(d).len(), d.kept().snap.known().len()), (0, 0));
    // Nothing of this is there.
    for i in [-1, 0, 99] {
        d.live(|l| l.invoke_choose_snap_app(i, 1));
        d.live(|l| l.invoke_pick_snap_app(i));
        d.live(|l| l.invoke_forget_snap_app(i));
        d.live(|l| l.invoke_choose_snap_apps(i));
    }
    assert!(d.kept().snap.known().is_empty());
});

scenario!(the_floating_ticklet_has_the_size_the_user_wants, |d| {
    let usual = shape(d);
    let wheel = |up: bool, ctrl: bool| {
        d.win.keys.set((ctrl, false));
        d.app().stage.body.ui.invoke_turned(if up { 60.0 } else { -60.0 });
        d.run(SECOND);
        d.win.keys.set((false, false));
    };
    wheel(true, false);
    assert_eq!(shape(d), usual, "only with Ctrl");
    (0..4).for_each(|_| wheel(true, true));
    let large = shape(d);
    assert_eq!(d.kept().size, 120);
    assert!((large.h - usual.h * 12 / 10).abs() <= 1 && large.w > usual.w, "{large:?}");
    assert_eq!((large.y, large.x + large.w), (usual.y, usual.x + usual.w), "it keeps its place at the edge");
    // In a bar it has the size of the bar, and afterwards its own again.
    front(d, WINDOW, bar(&[(300, 1000)]));
    assert!(sits(d) && shape(d).h == 30, "as high as this bar allows: {:?}", shape(d));
    wheel(true, true);
    assert_eq!(d.kept().size, 120);
    d.open_settings();
    d.live(|l| l.invoke_set_ticklet_size(500));
    assert_eq!(d.kept().size, 200);
    d.live(|l| l.invoke_choose_snapped_look(1));
    d.run(SECOND);
    let minimal = shape(d).w;
    d.live(|l| l.invoke_choose_snapped_look(0));
    d.run(SECOND);
    assert!(minimal > shape(d).w);
});

// Windows tells only once that the panel has lost the keyboard, and that can come while another window of CountLet has it.
scenario!(the_quick_panel_closes_wherever_the_user_goes, |d| {
    let is_open = |d: &Desk| d.app().views.panel.borrow().is_some();
    d.app().dialogs.open_panel();
    d.run(3 * SECOND);
    assert!(is_open(d));
    d.win.show_other(WINDOW, None);
    d.run(SECOND);
    assert!(!is_open(d));
    // Windows did not give it the keyboard, so the user is still in the other app.
    d.app().dialogs.open_panel();
    d.run(3 * SECOND);
    assert!(is_open(d));
    d.win.show_next(WINDOW, None);
    d.run(SECOND);
    assert!(!is_open(d));
    d.win.keep_front();
    d.app().dialogs.open_menu();
    d.run(SECOND);
    assert!(d.menu().is_some());
    d.win.show_next(WINDOW, None);
    d.run(SECOND);
    assert!(d.menu().is_none());
    // It has no keyboard, and the user clicks in the app that was in front all the time.
    let press = |elsewhere| {
        d.win.mouse_elsewhere.set(elsewhere);
        d.win.button.set(true);
        d.run(SECOND / 10);
        d.win.button.set(false);
        d.run(SECOND);
    };
    d.win.button.set(true);
    d.win.mouse_elsewhere.set(true);
    d.app().dialogs.open_menu();
    d.run(SECOND);
    d.win.button.set(false);
    d.run(SECOND);
    assert!(d.menu().is_some(), "that was the click that opened it");
    press(false);
    assert!(d.menu().is_some(), "on the menu itself");
    press(true);
    assert!(d.menu().is_none());
    d.app().dialogs.open_panel();
    d.run(SECOND);
    assert!(is_open(d));
    press(true);
    assert!(!is_open(d));
});
