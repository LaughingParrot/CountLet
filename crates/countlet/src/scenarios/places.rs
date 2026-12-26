//! Where the widget is: on one or more screens, in a title bar, and over a full-screen app.

use super::desk::{scenario, Desk, MINUTE, SECOND};
use crate::{
    parts::message::Speaker,
    win::{hub::News, screens::Screen},
};
use countlet_core::{
    alerts::Alert,
    engine::{Action, State},
    gaps::Bar,
    geometry::{Anchor, Rect},
    settings::{Place, Shape, WhenFloating, WhenFull},
};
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
    Some(Bar { width: 1200, top: 0, height: 32, free: free.to_vec(), dark: true })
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

scenario!(its_window_closes_or_is_minimised, |d| {
    let floating = shape(d);
    let id = d.win.others().0 as isize;
    front(d, WINDOW, bar(&[(300, 1000)]));
    d.win.other.take();
    d.news(News::Gone(id));
    d.run(SECOND);
    assert_eq!((sits(d), shape(d)), (false, floating), "back where it floated");
    front(d, WINDOW, bar(&[(300, 1000)]));
    assert!(sits(d));
    d.win.other.borrow_mut().as_mut().unwrap().minimised = true;
    d.news(News::Gone(id));
    d.run(SECOND);
    assert!(!sits(d));
    // News about windows that are long gone.
    for old in [0, -1, id, 12345] {
        d.news(News::Gone(old));
        d.news(News::Moved(old));
    }
    assert_eq!(shape(d), floating);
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

// ---- Beside the settings window ----

/// Opens, uses, covers, minimises and closes the settings window. The widget must not care.
fn settings_come_and_go(d: &Desk) {
    let look = |d: &Desk| (shape(d), d.app().stage.body.ui.get_disc(), sits(d), d.win.concealed.get());
    let before = look(d);
    assert!(!before.3);
    d.open_settings();
    d.run(5 * SECOND);
    assert_eq!(look(d), before, "open");
    d.app().views.open_page(crate::PageName::Clicks);
    d.click((false, false));
    assert_eq!(d.state(), State::Running, "it still works");
    d.click((false, true));
    d.app().timing.act(Action::Stop);
    assert_eq!(d.state(), State::Ready);
    d.win.settings_minimised.set(true);
    d.run(5 * SECOND);
    assert_eq!(look(d), before, "minimised");
    d.win.settings_minimised.set(false);
    d.run(5 * SECOND);
    d.close_settings();
    d.run(5 * SECOND);
    assert_eq!(look(d), before, "closed");
}

scenario!(the_settings_window_changes_nothing_about_the_widget, |d| {
    settings_come_and_go(d);
    d.app().hand.switch_shape();
    settings_come_and_go(d);
    // Even where the settings window will be.
    let r = shape(d);
    d.drag((900 - r.x, 400 - r.y));
    settings_come_and_go(d);
});

scenario!(the_settings_window_leaves_it_in_its_title_bar, |d| {
    front(d, WINDOW, bar(&[(300, 1000)]));
    assert!(sits(d));
    settings_come_and_go(d);
    d.app().hand.switch_shape();
    d.run(SECOND);
    settings_come_and_go(d);
});

scenario!(the_settings_window_leaves_it_in_the_taskbar, |d| {
    d.win.taskbar.replace(taskbar(&[(900, 1500)]));
    let r = shape(d);
    d.drag((1200 - r.x, 1056 - r.y - r.h / 2));
    d.run(SECOND);
    assert!(sits(d));
    settings_come_and_go(d);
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
    Some(Bar { width: 1920, top: 0, height: 48, free: free.to_vec(), dark: true })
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
    d.win.taskbar.replace(taskbar(&[(1300, 1330)]));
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
    d.win.show_other(Rect { w: 1500, ..WINDOW }, Some(Bar { width: 1500, top: 0, height: 32, free: vec![(300, 1300)], dark: true }));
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
    let wide = |free: &[(i32, i32)], height| Some(Bar { width: 1920, top: 0, height, free: free.to_vec(), dark: true });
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

scenario!(it_moves_to_a_quiet_place_once_for_each_window, closed |d| {
    d.prepare(|s| s.away.floating = WhenFloating::FadeAndMove);
    d.open();
    let (r, id) = (shape(d), d.win.others().0 as isize);
    d.win.show_other(WINDOW, None);
    d.news(News::QuietPlace { front: id, spot: (300, 300) });
    d.run(SECOND);
    assert_eq!(shape(d), r, "nobody asked for it");
    work_beside(d);
    assert_eq!(d.win.sought.get(), 1);
    d.news(News::QuietPlace { front: id, spot: (5000, 300) });
    d.run(SECOND);
    let there = shape(d);
    assert!(is_inside(there, FILM) && there != r, "{there:?}");
    d.news(News::QuietPlace { front: id + 1, spot: (300, 300) });
    work_beside(d);
    assert_eq!((shape(d), d.win.sought.get()), (there, 1), "not again");
    d.app().hand.switch_shape();
    assert_eq!(d.kept().shape, Shape::Disc);
});

scenario!(the_floating_ticklet_has_the_size_the_user_wants, |d| {
    let usual = shape(d);
    let wheel = |up: bool, ctrl: bool| {
        d.win.keys.set((ctrl, false));
        d.app().stage.body.ui.invoke_turned(up);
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
    assert!(sits(d) && shape(d).h == 27);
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
