//! There is only one TickLet: which window it belongs to, what happens when that is covered, how it goes into the
//! settings and out of them, and placing it by hand.

use super::desk::{scenario, Desk, SECOND};
use crate::win::{hub::News, pretend::Kind, screens::Screen};
use countlet_core::{
    finding::Level,
    gaps::Bar,
    geometry::Rect,
    settings::{Choice, Place},
};
use slint::Model;
use std::time::Duration;
use windows::Win32::Foundation::HWND;

const FILM: Rect = Rect { x: 0, y: 0, w: 1920, h: 1080 };
/// The window that TickLet is put on.
pub(super) const Z: Rect = Rect { x: 200, y: 100, w: 1200, h: 800 };
/// Below the title bar of Z.
pub(super) const LOW: Rect = Rect { x: 700, y: 400, w: 1100, h: 500 };

pub(super) fn shape(d: &Desk) -> Rect {
    d.app().stage.body.shape()
}

pub(super) fn bar(w: i32) -> Option<Bar> {
    Some(Bar { width: w, top: 0, height: 32, free: vec![(200, w - 150)], dark: None })
}

/// It floats, and its right end and its middle are where they were.
pub(super) fn floats_at(d: &Desk, was: Rect) {
    let r = shape(d);
    assert!(floats(d) && r.x + r.w == was.x + was.w && (r.y + r.h / 2 - was.y - was.h / 2).abs() < 2, "{was:?} {r:?}");
}

/// Another app comes to the front, and the one before stays open behind it.
pub(super) fn open(d: &Desk, frame: Rect) -> HWND {
    d.win.show_above(frame, bar(frame.w));
    let h = d.win.others();
    d.news(News::Front(h.0 as isize));
    d.run(2 * SECOND);
    h
}

pub(super) fn use_again(d: &Desk, h: HWND) {
    d.win.keep_front();
    d.win.return_to(h);
    d.news(News::Front(h.0 as isize));
    d.run(2 * SECOND);
}

/// A window moves, or gets another size.
pub(super) fn move_to(d: &Desk, h: HWND, frame: Rect) {
    d.win.change(h, |o| (o.frame, o.bar) = (frame, bar(frame.w)));
    d.news(News::Moved(h.0 as isize));
    d.run(3 * SECOND);
}

pub(super) fn is_on(d: &Desk, h: HWND) -> bool {
    let (r, f) = (shape(d), d.win.frame(h).unwrap());
    d.app().stage.seat.is_in(h.0 as isize) && r.y >= f.y && r.y + r.h <= f.y + 32
}

pub(super) fn floats(d: &Desk) -> bool {
    !d.app().stage.seat.is_taken()
}

pub(super) fn drag_to(d: &Desk, x: i32, y: i32) {
    let r = shape(d);
    d.drag((x - r.x - r.w / 2, y - r.y - r.h / 2));
    d.run(SECOND);
}

pub(super) fn follow(d: &Desk, on: bool) {
    d.app().snap.set_follow(on);
    d.run(SECOND);
}

/// Whether TickLet is in the settings, and where: -1 is below their title bar. There is never a second one.
pub(super) fn inside(d: &Desk) -> Option<i32> {
    let shown = d.live(|l| l.get_inside().then(|| l.get_seat()));
    assert_eq!(shown.is_some(), d.win.concealed.get(), "exactly one can be seen");
    shown
}

/// The user goes from the app in front to the settings.
pub(super) fn settings(d: &Desk) {
    d.win.keep_front();
    d.open_settings();
    d.run(SECOND);
}

// ---- Without Follow ----

scenario!(covered_it_slides_then_goes_to_the_window_on_top_and_comes_back, |d| {
    follow(d, false);
    let z = open(d, Z);
    let first = shape(d);
    assert!(is_on(d, z));
    let a = open(d, LOW);
    assert_eq!((is_on(d, z), shape(d)), (true, first), "another app in use is no reason to move");
    move_to(d, a, Rect { x: 1000, y: 50, ..LOW });
    assert!(is_on(d, z) && shape(d).x + shape(d).w <= 1000, "{:?}", shape(d));
    move_to(d, a, LOW);
    assert_eq!((is_on(d, z), shape(d)), (true, first), "its own place is free again");
    move_to(d, a, Rect { x: 100, y: 50, w: 1500, h: 700 });
    assert!(is_on(d, a), "{:?}", shape(d));
    move_to(d, a, LOW);
    assert_eq!((is_on(d, z), shape(d)), (true, first));
    assert!(!d.kept().snap.follow && d.kept().snap.place == Place::TitleBar);
});

scenario!(over_something_without_a_title_bar_it_floats, |d| {
    follow(d, false);
    let z = open(d, Z);
    let first = shape(d);
    let a = open(d, LOW);
    d.win.change(a, |o| o.kind = Kind::Bare);
    move_to(d, a, Rect { x: 100, y: 50, w: 1500, h: 700 });
    floats_at(d, first);
    move_to(d, a, LOW);
    assert_eq!((is_on(d, z), shape(d)), (true, first));
    // One of its own windows, such as Save, is no app to go to.
    d.win.lay_on_top(Rect { x: 1000, y: 80, w: 500, h: 300 }, Kind::Dialog);
    d.run(2 * SECOND);
    assert!(is_on(d, z) && shape(d).x + shape(d).w <= 1000, "it slides: {:?}", shape(d));
    d.win.lay_on_top(Rect { x: 150, y: 80, w: 1300, h: 300 }, Kind::Dialog);
    d.run(2 * SECOND);
    assert!(floats(d));
    d.win.on_top.borrow_mut().clear();
    d.run(4 * SECOND);
    assert_eq!((is_on(d, z), shape(d)), (true, first));
});

scenario!(something_that_is_there_only_for_a_moment_moves_nothing, |d| {
    follow(d, false);
    let z = open(d, Z);
    let first = shape(d);
    d.win.lay_on_top(Rect { x: 150, y: 80, w: 1300, h: 300 }, Kind::Dialog);
    d.run(Duration::from_millis(200));
    d.win.on_top.borrow_mut().clear();
    d.run(Duration::from_millis(200));
    assert_eq!((is_on(d, z), shape(d)), (true, first));
});

scenario!(when_its_window_closes_it_floats_where_it_was, |d| {
    follow(d, false);
    let z = open(d, Z);
    let first = shape(d);
    d.win.close_app(z);
    d.news(News::Gone(z.0 as isize));
    d.run(2 * SECOND);
    let r = shape(d);
    assert!(floats(d) && (r.x + r.w - first.x - first.w).abs() <= 1 && (r.y - first.y).abs() < 20, "{first:?} {r:?}");
    assert_eq!(d.kept().snap.place, Place::Free, "from now on");
    // It stays there, whatever is opened.
    open(d, LOW);
    assert_eq!((floats(d), shape(d)), (true, r));
});

scenario!(when_its_window_closes_over_another_title_bar_it_sits_there, |d| {
    follow(d, false);
    let below = open(d, Rect { y: 110, ..Z });
    d.app().snap.set_title_bar(false);
    d.app().snap.set_title_bar(true);
    let z = open(d, Z);
    drag_to(d, 900, 116);
    assert!(is_on(d, z));
    d.win.close_app(z);
    d.win.return_to(below);
    d.news(News::Gone(z.0 as isize));
    d.run(2 * SECOND);
    assert!(is_on(d, below), "{:?}", shape(d));
});

scenario!(minimised_it_waits_elsewhere_and_comes_back, |d| {
    follow(d, false);
    let a = open(d, LOW);
    let z = open(d, Z);
    drag_to(d, 900, 116);
    let first = shape(d);
    assert!(is_on(d, z));
    d.win.keep_front();
    d.win.change(z, |o| o.minimised = true);
    d.win.return_to(a);
    d.news(News::Gone(z.0 as isize));
    d.run(2 * SECOND);
    assert!(is_on(d, a), "{:?}", shape(d));
    d.win.change(z, |o| o.minimised = false);
    use_again(d, z);
    assert_eq!((is_on(d, z), shape(d)), (true, first));
});

// ---- With Follow ----

scenario!(put_on_another_window_it_stays_there_while_that_app_is_in_use, |d| {
    let z = open(d, Z);
    let a = open(d, LOW);
    assert!(is_on(d, a), "the app in use");
    drag_to(d, 900, 116);
    assert!(is_on(d, z), "{:?}", shape(d));
    let there = shape(d);
    d.run(10 * SECOND);
    assert_eq!((is_on(d, z), shape(d)), (true, there));
    // Covered completely, it goes to the app in use, and back.
    move_to(d, a, Rect { x: 100, y: 50, w: 1500, h: 700 });
    assert!(is_on(d, a));
    move_to(d, a, LOW);
    assert_eq!((is_on(d, z), shape(d)), (true, there));
    // Another app, and the first one again: that is over.
    let c = open(d, Rect { x: 60, y: 300, ..LOW });
    assert!(is_on(d, c));
    use_again(d, a);
    assert!(is_on(d, a), "{:?}", shape(d));
});

scenario!(an_app_without_a_title_bar_lets_it_float, |d| {
    let z = open(d, Z);
    let first = shape(d);
    let a = open(d, LOW);
    let there = shape(d);
    d.win.change(a, |o| o.kind = Kind::Bare);
    d.news(News::Front(a.0 as isize));
    d.run(2 * SECOND);
    floats_at(d, there);
    use_again(d, z);
    assert_eq!((is_on(d, z), shape(d)), (true, first));
});

scenario!(turned_on_while_it_floats_follow_changes_nothing_yet, |d| {
    follow(d, false);
    open(d, Z);
    drag_to(d, 900, 600);
    let r = shape(d);
    follow(d, true);
    let a = open(d, LOW);
    assert_eq!((floats(d), shape(d)), (true, r));
    drag_to(d, 1200, 416);
    assert!(is_on(d, a));
    let z = open(d, Z);
    assert!(is_on(d, z), "now it follows");
});

scenario!(a_drop_without_room_says_why_it_floats, |d| {
    let z = open(d, Z);
    drag_to(d, 900, 600);
    d.win.change(z, |o| o.bar = Some(Bar { free: vec![(0, 10)], ..o.bar.clone().unwrap() }));
    drag_to(d, 900, 116);
    assert!(floats(d) && d.said().contains("no free space"), "{}", d.said());
});

// ---- What it is about ----

scenario!(it_is_about_the_app_in_use_wherever_it_sits, |d| {
    follow(d, false);
    let z = open(d, Z);
    let a = open(d, LOW);
    assert!(is_on(d, z));
    assert_eq!(d.app().snap.last_app(), Some(a));
    settings(d);
    assert_eq!(d.app().snap.last_app(), Some(a), "also while the settings are in front");
});

// ---- In the settings ----

scenario!(from_a_title_bar_it_goes_into_the_one_of_the_settings, |d| {
    let z = open(d, Z);
    let first = shape(d);
    settings(d);
    assert_eq!(inside(d), Some(100));
    d.win.return_to(z);
    d.news(News::Front(z.0 as isize));
    d.run(2 * SECOND);
    assert_eq!((inside(d), is_on(d, z), shape(d)), (None, true, first), "the settings are still open");
    // Clicked again they take it in again.
    d.win.keep_front();
    d.app().views.moved.send(());
    d.run(2 * SECOND);
    assert_eq!(inside(d), Some(100));
    // Minimised and opened again.
    d.win.settings_minimised.set(true);
    d.run(SECOND);
    d.win.settings_minimised.set(false);
    d.run(SECOND);
    assert_eq!(inside(d), Some(100));
    d.win.settings_minimised.set(true);
    d.run(2 * SECOND);
    assert_eq!((inside(d), shape(d)), (None, first));
    d.win.settings_minimised.set(false);
    d.run(SECOND);
    d.win.return_to(z);
    d.close_settings();
    d.run(2 * SECOND);
    assert_eq!((d.win.concealed.get(), shape(d)), (false, first));
});

scenario!(from_the_desktop_it_goes_below_the_title_bar_of_the_settings, |d| {
    drag_to(d, 900, 600);
    let r = shape(d);
    d.open_settings();
    d.run(SECOND);
    assert_eq!(inside(d), Some(-1));
    // It works there, too.
    d.live(|l| l.invoke_face_clicked());
    assert_eq!(d.state(), countlet_core::engine::State::Running);
    d.live(|l| l.invoke_place_seat(40));
    assert_eq!((inside(d), d.kept().seat_in_settings), (Some(40), Some(40)));
    d.close_settings();
    d.run(SECOND);
    assert_eq!((d.win.concealed.get(), shape(d), floats(d)), (false, r, true));
});

scenario!(out_of_the_settings_it_goes_to_the_app_in_use, |d| {
    let z = open(d, Z);
    let a = open(d, LOW);
    settings(d);
    assert_eq!(inside(d), Some(100));
    d.win.return_to(z);
    d.news(News::Front(z.0 as isize));
    d.run(2 * SECOND);
    assert!(inside(d).is_none() && is_on(d, z), "{:?}", shape(d));
    // Without Follow it goes back where it was.
    follow(d, false);
    d.win.settings_minimised.set(true);
    d.run(SECOND);
    d.win.settings_minimised.set(false);
    d.win.keep_front();
    d.run(SECOND);
    assert_eq!(inside(d), Some(100));
    d.win.return_to(a);
    d.news(News::Front(a.0 as isize));
    d.run(2 * SECOND);
    assert!(inside(d).is_none() && is_on(d, z), "{:?}", shape(d));
});

/// Takes TickLet out of the settings and lets it go there.
pub(super) fn take_out(d: &Desk, to: (i32, i32)) {
    d.win.button.set(true);
    d.win.mouse.set((700, 220));
    d.live(|l| l.invoke_take_out());
    for part in 1..=4 {
        d.win.mouse.set((700 + (to.0 - 700) * part / 4, 220 + (to.1 - 220) * part / 4));
        d.run(Duration::from_millis(40));
    }
    d.win.button.set(false);
    d.live(|l| l.invoke_let_go());
    d.run(SECOND);
}

scenario!(dragged_out_of_the_settings_it_stays_where_it_is_dropped, |d| {
    d.open_settings();
    d.run(SECOND);
    assert_eq!(inside(d), Some(-1));
    take_out(d, (300, 950));
    let r = shape(d);
    assert_eq!((inside(d), (r.x + r.w / 2, r.y + r.h / 2)), (None, (300, 950)));
    d.run(5 * SECOND);
    assert_eq!(inside(d), None);
    d.close_settings();
    d.run(SECOND);
    assert_eq!(shape(d), r);
});

scenario!(dropped_on_the_settings_it_is_in_them, |d| {
    let first = shape(d);
    d.open_settings();
    d.run(SECOND);
    // On a page: below the title bar.
    d.live(|l| l.invoke_place_seat(40));
    take_out(d, (900, 600));
    assert_eq!(inside(d), Some(-1));
    // Into their title bar, at that place.
    take_out(d, (1000, 185));
    let at = inside(d).unwrap();
    assert!((30..80).contains(&at), "{at}");
    assert_eq!(d.kept().seat_in_settings, Some(at as u8));
    d.close_settings();
    d.run(SECOND);
    assert_eq!((shape(d), floats(d)), (first, true), "its place outside is as before");
});

scenario!(settings_over_its_title_bar_take_it_in_until_it_can_be_seen, |d| {
    let z = open(d, Z);
    let first = shape(d);
    settings(d);
    take_out(d, (900, 116));
    assert!(inside(d).is_none() && is_on(d, z), "{:?}", shape(d));
    let frame = d.win.settings_frame.get();
    d.win.settings_frame.set(Rect { y: 40, ..frame });
    d.run(SECOND);
    assert_eq!(inside(d), Some(100));
    d.win.settings_frame.set(frame);
    d.run(2 * SECOND);
    assert!(inside(d).is_none() && is_on(d, z) && shape(d).y == first.y);
});

scenario!(turned_off_it_is_nowhere, |d| {
    d.open_settings();
    d.run(SECOND);
    d.live(|l| l.invoke_turn_ticklet(false));
    assert!(d.win.concealed.get() && !d.live(|l| l.get_ticklet()));
    d.live(|l| l.invoke_turn_ticklet(true));
    d.run(SECOND);
    assert_eq!(inside(d), Some(-1));
});

// ---- Full screen ----

fn whole(d: &Desk) -> HWND {
    open(d, FILM)
}

scenario!(floating_it_goes_into_the_title_bar_of_a_full_screen_app_and_back, |d| {
    let z = open(d, Z);
    drag_to(d, 900, 600);
    let r = shape(d);
    let film = whole(d);
    assert!(is_on(d, film) && !d.app().stage.sight.is_full(), "{:?}", shape(d));
    assert_eq!(d.kept().snap.place, Place::Free);
    d.run(10 * SECOND);
    assert!(is_on(d, film));
    d.win.close_app(film);
    d.win.return_to(z);
    d.news(News::Gone(film.0 as isize));
    d.news(News::Front(z.0 as isize));
    d.run(2 * SECOND);
    assert_eq!((floats(d), shape(d)), (true, r));
});

scenario!(a_game_is_never_read, |d| {
    drag_to(d, 900, 600);
    d.win.in_game.set(true);
    d.win.ways.borrow_mut().clear();
    d.win.show_above(FILM, bar(1920));
    d.news(News::Front(d.win.others().0 as isize));
    d.run(5 * SECOND);
    assert!(floats(d) && d.app().stage.sight.is_full() && d.win.ways.borrow().is_empty());
});

scenario!(a_taskbar_above_a_film_holds_it, |d| {
    d.win.taskbar.replace(Some(Bar { width: 1920, top: 0, height: 48, free: vec![(900, 1500)], dark: None }));
    let r = shape(d);
    d.win.taskbar_above.set(true);
    d.win.show_above(FILM, None);
    let film = d.win.others();
    d.news(News::Front(film.0 as isize));
    d.run(3 * SECOND);
    assert!(d.app().stage.seat.taskbar().is_some() && !d.app().stage.sight.is_full(), "{:?}", shape(d));
    d.win.close_app(film);
    d.news(News::Gone(film.0 as isize));
    d.run(2 * SECOND);
    assert_eq!((floats(d), shape(d)), (true, r));
});

scenario!(over_a_film_it_goes_to_the_corner_far_from_the_mouse, |d| {
    drag_to(d, 900, 600);
    d.win.mouse.set((1800, 100));
    d.win.show_above(FILM, None);
    d.news(News::Front(d.win.others().0 as isize));
    d.run(2 * SECOND);
    let there = shape(d);
    assert!(there.x < 60 && there.y > 980, "{there:?}");
    d.win.mouse.set((100, 1000));
    d.run(5 * SECOND);
    assert_eq!(shape(d), there, "the corner is chosen once");
});

// ---- Screens ----

scenario!(it_goes_back_to_a_screen_that_is_plugged_in_again, |d| {
    let second = Screen::new(Rect::new(-2560, -300, 2560, 1440), Rect::new(-2560, -300, 2560, 1392), false);
    d.win.screens.borrow_mut().push(second);
    d.news(News::Surroundings);
    drag_to(d, -1200, 400);
    let there = shape(d);
    d.win.screens.borrow_mut().pop();
    d.news(News::Surroundings);
    assert_ne!(shape(d), there);
    d.win.screens.borrow_mut().push(second);
    d.news(News::Surroundings);
    assert_eq!(shape(d), there);
});

// ---- By hand ----

fn by_hand(d: &Desk) {
    d.win.no_lists.set(true);
    d.live(|l| l.invoke_open_snap_apps(true));
    d.live(|l| l.invoke_choose_snap_app(0, 4));
    assert_eq!(d.kept().snap.choice("editor.exe"), Choice::Way(Level::Hand));
    d.run(SECOND);
}

fn cover(d: &Desk) -> Option<crate::PlacingWindow> {
    d.win.placing.borrow().upgrade().filter(|_| d.app().stage.placing.get())
}

scenario!(by_hand_the_user_puts_it_there_and_comes_back_to_the_settings, |d| {
    let z = open(d, Z);
    d.app().snap.fits();
    settings(d);
    by_hand(d);
    assert!(d.win.settings_minimised.get() && cover(d).is_some() && is_on(d, z) && !d.win.concealed.get());
    // A click on TickLet does nothing now.
    d.click((false, false));
    assert_eq!(d.state(), countlet_core::engine::State::Ready);
    drag_to(d, 700, 116);
    let there = shape(d);
    assert!(is_on(d, z) && (there.x + there.w / 2 - 700).abs() < 4, "{there:?}");
    cover(d).unwrap().invoke_done(true);
    d.run(2 * SECOND);
    assert!(cover(d).is_none() && !d.win.settings_minimised.get());
    assert_eq!(d.live(|l| l.get_snap_apps().row_data(0).unwrap().place), "Your place");
    d.close_settings();
    d.run(2 * SECOND);
    assert_eq!((is_on(d, z), shape(d)), (true, there));
});

scenario!(a_call_while_it_is_placed_by_hand_leaves_no_blue_area, |d| {
    open(d, Z);
    d.app().snap.fits();
    settings(d);
    by_hand(d);
    let r = shape(d);
    d.win.mouse.set((r.x + r.w / 2, r.y + r.h / 2));
    d.win.button.set(true);
    d.app().stage.body.ui.invoke_pressed();
    d.win.mouse.set((700, 116));
    d.app().stage.body.ui.invoke_dragged();
    d.run(SECOND);
    assert!(d.app().snap.landing_shown().is_some());
    d.call(true);
    d.run(SECOND);
    assert!(cover(d).is_none() && d.app().snap.landing_shown().is_none());
    d.win.button.set(false);
    d.app().stage.body.ui.invoke_released();
    d.run(SECOND);
    assert!(d.app().snap.landing_shown().is_none());
});

scenario!(by_hand_it_keeps_its_size_and_its_middle_where_the_title_bar_is_high_enough, |d| {
    // As large as it floats.
    const LARGE: i32 = 44;
    let high = |height| Some(Bar { height, ..bar(Z.w).unwrap() });
    let z = open(d, Z);
    let sits = |d: &Desk| d.app().stage.seat.is_in(z.0 as isize);
    d.win.change(z, |o| o.bar = high(60));
    d.run(4 * SECOND);
    assert!(sits(d) && shape(d).h == LARGE, "found by CountLet it is as large: {:?}", shape(d));
    d.app().snap.fits();
    settings(d);
    by_hand(d);
    drag_to(d, 700, 130);
    let there = shape(d);
    assert!(sits(d) && there.h == LARGE, "{there:?}");
    assert!((there.x + there.w / 2 - 700).abs() < 4 && (there.y + there.h / 2 - 130).abs() < 2, "{there:?}");
    cover(d).unwrap().invoke_done(true);
    d.close_settings();
    d.run(5 * SECOND);
    assert_eq!((sits(d), shape(d)), (true, there), "also after the checks");
    // A low title bar still makes it smaller, around the same middle.
    d.win.change(z, |o| o.bar = high(30));
    drag_to(d, 800, 115);
    let low = shape(d);
    assert!(is_on(d, z) && low.h <= 30 && (low.x + low.w / 2 - 800).abs() < 4, "{low:?}");
});

scenario!(esc_and_a_place_outside_the_title_bar_save_nothing, |d| {
    let z = open(d, Z);
    d.app().snap.fits();
    let (first, spots) = (shape(d), d.kept().snap.spots);
    let floating = d.kept().position;
    for (to, save) in [((700, 116), false), ((700, 700), true)] {
        d.win.keep_front();
        d.app().views.open_settings();
        d.run(SECOND);
        by_hand(d);
        assert!(cover(d).is_some());
        drag_to(d, to.0, to.1);
        cover(d).unwrap().invoke_done(save);
        d.run(SECOND);
        assert_eq!((d.kept().snap.spots, d.kept().position), (spots.clone(), floating));
        d.close_settings();
        d.win.return_to(z);
        d.news(News::Front(z.0 as isize));
        d.run(2 * SECOND);
        // Now it is an app by hand, so it may be larger, but at the same place.
        let now = shape(d);
        assert_eq!((is_on(d, z), now.x + now.w), (true, first.x + first.w), "{save}");
    }
});

scenario!(an_app_that_is_not_open_waits_for_its_turn, |d| {
    d.app().stage.saved.set(|s| s.snap.choose("editor.exe", Choice::Way(Level::Ask)));
    d.open_settings();
    by_hand(d);
    assert!(cover(d).is_none() && !d.win.settings_minimised.get());
    d.close_settings();
    // Not over a film and not in a call.
    d.call(true);
    open(d, Z);
    assert!(cover(d).is_none());
    d.call(false);
    let a = open(d, LOW);
    assert!(cover(d).is_some() && is_on(d, a));
    d.call(true);
    d.run(SECOND);
    assert!(cover(d).is_none(), "a call ends it at once");
});

scenario!(it_stays_in_the_settings_when_its_own_title_bar_has_no_place_any_more, |d| {
    let z = open(d, Z);
    settings(d);
    take_out(d, (900, 116));
    assert!(inside(d).is_none() && is_on(d, z));
    // The settings come over it, so it waits in them.
    let frame = d.win.settings_frame.get();
    d.win.settings_frame.set(Rect { y: 40, ..frame });
    d.run(SECOND);
    assert!(inside(d).is_some());
    d.win.change(z, |o| o.bar = None);
    d.app().snap.forget(None);
    d.run(6 * SECOND);
    assert!(floats(d), "there is nothing left in that title bar");
    assert!(inside(d).is_some(), "not over the settings");
});

scenario!(a_place_by_hand_is_kept_even_if_places_are_not, |d| {
    let z = open(d, Z);
    d.app().snap.set_remember_places(false);
    d.app().snap.fits();
    assert!(d.kept().snap.spots.is_empty());
    let app = d.app().stage.seat.with(|s| s.app.clone()).unwrap();
    d.app().snap.choose(std::slice::from_ref(&app), Choice::Way(Level::Hand));
    d.run(SECOND);
    assert!(is_on(d, z) && d.kept().snap.spot(&app).is_some());
    d.app().snap.set_remember_places(false);
    assert!(d.kept().snap.spot(&app).is_some());
    d.app().snap.choose(std::slice::from_ref(&app), Choice::Automatic);
    assert_eq!(d.kept().snap.spot(&app), None);
});

scenario!(a_button_that_an_app_adds_after_opening_is_not_covered_for_long, |d| {
    let z = open(d, Z);
    let other = open(d, Rect { x: 100, ..Z });
    d.win.keep_front();
    d.win.return_to(z);
    d.news(News::Front(z.0 as isize));
    d.run(Duration::from_millis(500));
    let first = shape(d);
    assert!(is_on(d, z) && !is_on(d, other));
    let right = first.x + first.w - Z.x;
    d.win.change(z, |o| o.bar = Some(Bar { free: vec![(200, right - 20)], ..bar(Z.w).unwrap() }));
    d.run(Duration::from_millis(1200));
    assert!(is_on(d, z) && shape(d).x + shape(d).w <= Z.x + right - 20, "{:?}", shape(d));
});
