//! How TickLet moves: where it goes when something else comes to the front, and that the user can see its way there.

use super::{
    desk::{scenario, Desk, SECOND},
    one::*,
};
use crate::win::{hub::News, pretend::Kind};
use countlet_core::{gaps::Bar, geometry::Rect, settings::Place};
use std::time::Duration;

const MOMENT: Duration = Duration::from_millis(20);

/// Another app comes to the front, and only a moment passes.
fn switch(d: &Desk, frame: Rect) {
    d.win.show_above(frame, bar(frame.w));
    d.news(News::Front(d.win.others().0 as isize));
}

// ---- Following ----

scenario!(a_drop_on_a_bar_that_tells_nothing_is_no_wish_to_float, |d| {
    let z = open(d, Z);
    d.win.change(z, |o| o.bar = None);
    drag_to(d, 900, 600);
    assert_eq!(d.kept().snap.place, Place::Free, "away from every title bar it is");
    drag_to(d, 900, 116);
    d.run(Duration::from_millis(1600));
    assert!(d.said().contains("no free space"), "{}", d.said());
    d.run(5 * SECOND);
    let r = shape(d);
    assert!(floats(d) && (r.x + r.w / 2 - 900).abs() < 4, "{r:?}");
    let a = open(d, LOW);
    assert!(is_on(d, a), "it still follows: {:?}", shape(d));
});

scenario!(a_quick_drop_waits_for_the_answer, |d| {
    let z = open(d, Z);
    d.win.change(z, |o| o.bar = None);
    drag_to(d, 900, 600);
    let r = shape(d);
    d.drag((900 - r.x - r.w / 2, 116 - r.y - r.h / 2));
    d.win.change(z, |o| o.bar = bar(Z.w));
    d.run(2 * SECOND);
    let r = shape(d);
    assert!(is_on(d, z) && (r.x + r.w / 2 - 900).abs() < 4, "{r:?}");
});

scenario!(a_quick_drop_on_another_window_waits_for_its_answer, |d| {
    // The bar that it leaves is known, and that says nothing about the other one.
    follow(d, false);
    let z = open(d, Z);
    let a = open(d, LOW);
    assert!(is_on(d, z));
    d.win.change(a, |o| o.bar = None);
    let r = shape(d);
    d.drag((1200 - r.x - r.w / 2, 416 - r.y - r.h / 2));
    d.win.change(a, |o| o.bar = bar(LOW.w));
    d.run(2 * SECOND);
    let r = shape(d);
    assert!(is_on(d, a) && (r.x + r.w / 2 - 1200).abs() < 4, "{r:?}");
});

scenario!(search_and_other_parts_of_windows_do_not_move_it, |d| {
    let z = open(d, Z);
    let first = shape(d);
    d.win.show_above(LOW, None);
    let search = d.win.others();
    d.win.change(search, |o| o.kind = Kind::Passing);
    d.news(News::Front(search.0 as isize));
    d.run(5 * SECOND);
    assert_eq!((is_on(d, z), shape(d)), (true, first));
});

scenario!(minimised_and_back_it_is_exactly_where_it_was, |d| {
    d.app().snap.set_remember_places(false);
    let z = open(d, Z);
    drag_to(d, 900, 116);
    let there = shape(d);
    assert!(is_on(d, z) && (there.x + there.w / 2 - 900).abs() < 4, "{there:?}");
    d.win.keep_front();
    d.win.change(z, |o| o.minimised = true);
    d.news(News::Gone(z.0 as isize));
    let a = open(d, LOW);
    assert!(is_on(d, a));
    d.win.change(z, |o| o.minimised = false);
    use_again(d, z);
    assert_eq!((is_on(d, z), shape(d)), (true, there));
    assert!(d.kept().snap.spots.is_empty(), "no place is saved");
});

scenario!(a_new_window_gets_it_soon_after_it_has_drawn_its_bar, |d| {
    open(d, Z);
    d.win.show_above(LOW, None);
    let a = d.win.others();
    d.news(News::Front(a.0 as isize));
    d.run(Duration::from_millis(250));
    d.win.change(a, |o| o.bar = bar(LOW.w));
    d.run(Duration::from_millis(250));
    assert!(is_on(d, a), "{:?}", shape(d));
});

// ---- The way there ----

scenario!(it_glides_from_one_title_bar_to_another, |d| {
    d.win.animated.set(true);
    let z = open(d, Z);
    let from = d.win.put_at.get();
    let below = Rect { y: 500, ..Z };
    d.win.show_above(below, bar(below.w));
    let a = d.win.others();
    d.news(News::Front(a.0 as isize));
    let mut way = vec![from];
    for _ in 0..50 {
        d.run(MOMENT);
        assert!(!d.win.concealed.get() && !d.app().stage.body.ui.get_away(), "it can be seen all the time");
        let r = d.win.put_at.get();
        if way.last() != Some(&r) {
            way.push(r);
        }
    }
    assert!(is_on(d, a) && !is_on(d, z));
    let whole = (way[way.len() - 1].y - from.y).abs();
    let longest = way.windows(2).map(|w| (w[1].y - w[0].y).abs()).max().unwrap();
    assert!(way.len() > 6 && longest * 3 < whole, "{longest} of {whole}: {way:?}");
});

scenario!(called_elsewhere_on_its_way_it_goes_on_from_where_it_is, |d| {
    d.win.animated.set(true);
    open(d, Z);
    switch(d, LOW);
    for _ in 0..50 {
        if d.app().stage.seat.slide.get().is_none() {
            d.run(MOMENT);
        }
    }
    assert!(d.app().stage.seat.slide.get().is_some());
    d.run(Duration::from_millis(100));
    let there = d.win.put_at.get();
    d.app().snap.lift();
    d.app().snap.return_to_place();
    d.run(MOMENT);
    let r = d.win.put_at.get();
    assert!((r.x - there.x).abs() < 160 && (r.y - there.y).abs() < 160, "{there:?} {r:?}");
});

scenario!(caught_on_its_way_it_is_in_the_hand_at_once, |d| {
    d.win.animated.set(true);
    open(d, Z);
    let before = shape(d);
    switch(d, Rect { y: 700, ..LOW });
    for _ in 0..50 {
        if d.app().stage.seat.slide.get().is_none() {
            d.run(MOMENT);
        }
    }
    d.run(Duration::from_millis(60));
    let seen = d.win.put_at.get();
    d.drag((10, 0));
    let r = shape(d);
    assert!((r.y - before.y).abs() < 200 && (d.win.put_at.get().y - seen.y).abs() < 200, "{before:?} {seen:?} {r:?}");
});

scenario!(when_it_has_to_float_it_floats_where_it_is, |d| {
    for why in ["no title bar", "no room", "minimised", "closed"] {
        let z = open(d, Z);
        let was = shape(d);
        assert!(is_on(d, z), "{why}");
        match why {
            "no title bar" => {
                d.win.show_above(LOW, None);
                d.win.change(d.win.others(), |o| o.kind = Kind::Bare);
                d.news(News::Front(d.win.others().0 as isize));
            }
            "no room" => {
                d.win.show_above(LOW, Some(Bar { free: vec![(0, 10)], ..bar(LOW.w).unwrap() }));
                d.news(News::Front(d.win.others().0 as isize));
            }
            "minimised" => {
                d.win.behind.borrow_mut().clear();
                d.win.change(z, |o| o.minimised = true);
                d.news(News::Gone(z.0 as isize));
            }
            _ => {
                d.win.behind.borrow_mut().clear();
                d.win.close_app(z);
                d.news(News::Gone(z.0 as isize));
            }
        }
        d.run(5 * SECOND);
        floats_at(d, was);
    }
});

// ---- Never over a search box or a button ----

/// The part of this title bar with a search box, from the left of the window.
const BOX: (i32, i32) = (500, 700);

fn with_box(d: &Desk) -> isize {
    let z = open(d, Z);
    d.win.change(z, |o| o.bar = Some(Bar { free: vec![(200, BOX.0), (BOX.1, Z.w - 150)], ..o.bar.clone().unwrap() }));
    d.run(5 * SECOND);
    z.0 as isize
}

/// What the user sees of TickLet, from the left of the window.
fn seen(d: &Desk) -> (i32, i32) {
    let (r, body) = (d.win.put_at.get(), &d.app().stage.body);
    let side = body.px(body.ui.get_side());
    let w = d.app().stage.shape_size().0;
    let right = if body.ui.get_left() { r.x + side + w } else { r.x + r.w - side };
    (right - w - Z.x, right - Z.x)
}

fn covers_the_box(d: &Desk) -> bool {
    let (a, b) = seen(d);
    a < BOX.1 && b > BOX.0
}

fn hold(d: &Desk) {
    let r = shape(d);
    d.win.mouse.set((r.x + r.w / 2, r.y + r.h / 2));
    d.win.button.set(true);
    d.app().stage.body.ui.invoke_pressed();
}

fn carry(d: &Desk, to: (i32, i32)) {
    d.win.mouse.set(to);
    d.app().stage.body.ui.invoke_dragged();
    d.run(Duration::from_millis(10));
}

scenario!(it_never_glides_over_a_search_box, |d| {
    let z = with_box(d);
    drag_to(d, Z.x + 350, 116);
    assert!(seen(d).1 <= BOX.0, "{:?}", seen(d));
    d.app().snap.set_remember_places(false);
    d.win.animated.set(true);
    d.app().snap.forget(None);
    let mut ways = vec![];
    for _ in 0..60 {
        d.run(Duration::from_millis(10));
        ways.push(seen(d));
        assert!(!covers_the_box(d), "{ways:?}");
    }
    assert!(seen(d).0 >= BOX.1 && d.app().stage.seat.is_in(z), "{ways:?}");
    ways.dedup();
    assert!(ways.len() > 4, "it still glides at both ends: {ways:?}");
});

scenario!(forgetting_another_app_does_not_move_it, |d| {
    d.app().snap.set_remember_places(false);
    let z = open(d, Z);
    drag_to(d, 900, 116);
    let there = shape(d);
    d.app().snap.forget(Some(&["other.exe".to_string()]));
    d.run(2 * SECOND);
    assert_eq!((is_on(d, z), shape(d)), (true, there));
    d.app().snap.forget(Some(&["editor.exe".to_string()]));
    d.run(2 * SECOND);
    assert!(is_on(d, z) && shape(d) != there, "its own place is forgotten");
});

scenario!(in_the_hand_it_stays_beside_a_search_box, |d| {
    for animated in [false, true] {
        with_box(d);
        d.win.animated.set(animated);
        hold(d);
        let mut x = d.win.mouse.get().0;
        while x > Z.x + 330 {
            x -= 6;
            carry(d, (x, 118));
            assert!(!covers_the_box(d), "{animated} {x}: {:?}", seen(d));
        }
        d.run(SECOND);
        let (a, b) = seen(d);
        assert!(((a + b) / 2 - 330).abs() < 20, "it is with the mouse again: {a} {b}");
        // Below the title bar it is free.
        carry(d, (Z.x + 600, 400));
        d.run(SECOND);
        assert!(covers_the_box(d) && d.win.put_at.get().y > 300);
        carry(d, (Z.x + 590, 116));
        d.run(SECOND);
        assert!(!covers_the_box(d), "{:?}", seen(d));
        let held = d.win.put_at.get();
        d.win.button.set(false);
        d.app().stage.body.ui.invoke_released();
        d.run(SECOND);
        assert!((d.win.put_at.get().x - held.x).abs() < 3, "it stays where it was seen");
        d.win.animated.set(false);
        d.win.keep_front();
    }
});

scenario!(a_blue_area_shows_where_it_lands, |d| {
    with_box(d);
    let area = || d.app().snap.landing_shown();
    assert_eq!(area(), None);
    hold(d);
    // The mouse is over the search box, where it cannot land.
    carry(d, (Z.x + BOX.0 + 40, 116));
    d.run(SECOND);
    let there = area().expect("it is shown over a title bar");
    assert_eq!(there, d.app().stage.shown_shape());
    carry(d, (Z.x + 600, 400));
    assert_eq!(area(), None, "it would float here");
    carry(d, (Z.x + 590, 116));
    d.run(SECOND);
    let there = area().expect("back over the title bar");
    d.win.button.set(false);
    d.app().stage.body.ui.invoke_released();
    d.run(SECOND);
    let end = |r: Rect| (r.x + r.w, r.y, r.h);
    // Put down it is narrower, without its dot.
    assert_eq!((area(), end(shape(d))), (None, end(there)), "it lies where the area was, and the area is gone");
});

scenario!(a_window_that_is_not_ready_at_first_gets_it_soon, |d| {
    let z = open(d, Z);
    d.win.keep_front();
    d.win.change(z, |o| o.minimised = true);
    d.news(News::Gone(z.0 as isize));
    let a = open(d, LOW);
    assert!(is_on(d, a));
    d.win.keep_front();
    d.win.return_to(z);
    d.win.change(z, |o| o.minimised = true);
    d.news(News::Front(z.0 as isize));
    d.run(Duration::from_millis(300));
    d.win.change(z, |o| o.minimised = false);
    d.run(Duration::from_millis(700));
    assert!(is_on(d, z), "{:?}", shape(d));
});

scenario!(covered_only_while_it_opens_a_window_still_gets_it, |d| {
    let z = open(d, Z);
    let a = open(d, LOW);
    assert!(is_on(d, a));
    let over = d.win.lay_on_top(Rect { x: Z.x - 50, y: Z.y - 50, w: Z.w + 100, h: 150 }, Kind::Passing);
    d.win.keep_front();
    d.win.return_to(z);
    d.news(News::Front(z.0 as isize));
    d.run(Duration::from_millis(600));
    assert!(!is_on(d, z), "covered");
    d.win.on_top.borrow_mut().retain(|(h, _)| *h != over);
    d.run(SECOND);
    assert!(is_on(d, z), "{:?}", shape(d));
});

scenario!(an_answer_that_takes_long_still_counts, |d| {
    open(d, Z);
    d.win.late.replace(Some(vec![]));
    switch(d, LOW);
    let a = d.win.others();
    d.run(Duration::from_millis(2800));
    let first = d.win.late.borrow().as_ref().unwrap()[0].clone();
    d.news(News::Bar(first));
    d.run(SECOND);
    assert!(is_on(d, a), "{:?}", shape(d));
});

scenario!(in_an_app_that_answers_slowly_it_is_back_at_once, |d| {
    d.win.late.replace(Some(vec![]));
    switch(d, Z);
    let z = d.win.others();
    d.run(Duration::from_millis(900));
    let all = d.win.late.take().unwrap();
    all.into_iter().for_each(|f| d.news(News::Bar(f)));
    d.run(SECOND);
    let there = shape(d);
    assert!(is_on(d, z));
    let a = open(d, LOW);
    assert!(is_on(d, a));
    d.win.late.replace(Some(vec![]));
    d.win.keep_front();
    d.win.return_to(z);
    d.news(News::Front(z.0 as isize));
    d.run(Duration::from_millis(300));
    assert_eq!((is_on(d, z), shape(d)), (true, there));
    assert!(!d.win.late.borrow().as_ref().unwrap().is_empty(), "it still asks whether that is so");
});

// ---- The settings ----

scenario!(settings_that_come_to_the_front_take_it_in, |d| {
    let z = open(d, Z);
    settings(d);
    d.win.return_to(z);
    d.news(News::Front(z.0 as isize));
    d.run(2 * SECOND);
    assert!(inside(d).is_none() && is_on(d, z), "they are open behind it");
    d.win.keep_front();
    d.run(SECOND);
    assert_eq!(inside(d), Some(100));
    // Taken out by the user, it stays out as long as they go on there.
    take_out(d, (900, 116));
    d.run(5 * SECOND);
    assert_eq!(inside(d), None);
});

scenario!(behind_the_settings_nothing_is_aimed_at, |d| {
    open(d, Z);
    settings(d);
    let f = d.win.settings_frame.get();
    d.win.settings_frame.set(Rect { y: Z.y - 5, ..f });
    d.run(SECOND);
    let s = d.app().stage.saved.settings().borrow().snap.clone();
    d.app().stage.body.set_shape(Rect::new(f.x + 200, Z.y + 2, 120, 28));
    assert!(crate::widget::aim::bar_under(&d.app().stage, &s).is_none());
});

// ---- What it says ----

fn card(d: &Desk) -> Option<String> {
    d.win.message.borrow().upgrade().map(|m| m.get_note().app.to_string()).filter(|a| !a.is_empty())
}

scenario!(what_is_said_about_an_app_ends_when_it_leaves_that_app, |d| {
    let a = open(d, LOW);
    open(d, Z);
    for leave in [0, 1, 2] {
        d.app().snap.fits();
        d.run(SECOND);
        assert!(card(d).is_some());
        match leave {
            0 => drop(open(d, Rect { y: 500, ..LOW })),
            1 => drag_to(d, 900, 600),
            _ => settings(d),
        }
        d.run(SECOND);
        assert!(card(d).is_none(), "{leave}");
        use_again(d, a);
        drag_to(d, LOW.x + 500, LOW.y + 16);
        assert!(is_on(d, a));
    }
});

scenario!(a_full_bar_says_so, |d| {
    let z = open(d, Z);
    drag_to(d, 900, 600);
    d.win.change(z, |o| o.bar = Some(Bar { free: vec![(0, 10)], ..o.bar.clone().unwrap() }));
    drag_to(d, 900, 116);
    assert!(floats(d) && d.said().contains("no free space"));
    let a = open(d, LOW);
    assert!(is_on(d, a), "{:?}", shape(d));
});
