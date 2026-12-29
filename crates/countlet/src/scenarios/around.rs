//! The panel around TickLet.

use super::desk::*;
use crate::{win::{hotkeys::ESC, hub::News, pretend::EDITOR}, AroundButton, AroundWindow};
use countlet_core::{
    gaps::Bar,
    geometry::Rect,
    settings::{Pause, Place, Settings, Shape},
};
use slint::Model;

const WINDOW: Rect = Rect::new(200, 100, 1200, 700);

fn bar() -> Option<Bar> {
    Some(Bar { width: 1200, top: 0, height: 32, free: vec![(300, 1000)], dark: None })
}

fn on(s: &mut Settings) {
    (s.usage.on, s.usage.sites, s.health.on) = (true, true, true);
}

fn front(d: &Desk, bar: Option<Bar>) {
    d.win.show_other(WINDOW, bar);
    d.news(News::Front(d.win.others().0 as isize));
    d.run(SECOND);
}

fn open(d: &Desk) -> AroundWindow {
    let r = d.app().stage.body.shape();
    d.win.mouse.set((r.x + 8, r.y + r.h / 2));
    d.app().stage.body.ui.invoke_asked();
    d.settle();
    panel(d).expect("the panel is open")
}

fn panel(d: &Desk) -> Option<AroundWindow> {
    d.win.around.borrow().upgrade()
}

fn button(d: &Desk, row: i32, i: i32) -> AroundButton {
    let w = panel(d).unwrap();
    let all = if row == 0 { w.get_everywhere() } else { w.get_here() };
    all.row_data(i as usize).unwrap()
}

/// A click on this button. Gives how it stands then.
fn press(d: &Desk, row: i32, i: i32) -> String {
    panel(d).unwrap().invoke_pressed(row, i);
    d.settle();
    button(d, row, i).name.into()
}

fn exe() -> String {
    EDITOR.into()
}

const TRACKING: i32 = 0;
const ALERTS: i32 = 1;
const LIMIT: i32 = 2;
const SNAPPING: i32 = 3;
const CALL: i32 = 4;

scenario!(each_button_changes_the_list_of_the_app, closed |d| {
    d.prepare(on);
    d.open();
    front(d, None);
    let w = open(d);
    assert!(w.get_about() != "" && !w.get_snapped());
    let read = |f: fn(&Settings, &str) -> bool| f(&d.kept(), &exe());
    assert_eq!(press(d, 1, ALERTS), "Alerts: off");
    assert!(read(|s, e| s.health.regular_except.matches(e)));
    assert_eq!(press(d, 1, ALERTS), "Alerts: on");
    assert!(!read(|s, e| s.health.regular_except.matches(e)));
    assert_eq!(press(d, 1, LIMIT), "App limit: 30 min");
    assert!(read(|s, e| s.health.limits[0].name == e && !s.health.limits[0].site));
    assert_eq!(press(d, 1, CALL), "Call app: on");
    assert!(read(|s, e| s.health.calls.has(false, e)));
    assert_eq!(press(d, 1, TRACKING), "Tracking: off");
    assert!(read(|s, e| s.usage.is_excepted(e)));
    assert!(!button(d, 1, LIMIT).usable);
    assert_eq!(press(d, 1, TRACKING), "Tracking: on");
    assert_eq!(button(d, 1, LIMIT).name, "App limit: 30 min", "it was kept");
});

scenario!(each_button_changes_the_list_of_the_website, closed |d| {
    d.prepare(on);
    d.open();
    front(d, None);
    d.win.site.replace(Some("video.example".into()));
    let w = open(d);
    assert_eq!(w.get_about(), "video.example");
    // Another tab does not change an open panel.
    d.win.site.replace(Some("other.example".into()));
    assert_eq!(press(d, 1, TRACKING), "Tracking: off");
    press(d, 1, TRACKING);
    assert_eq!(press(d, 1, ALERTS), "Alerts: off");
    assert_eq!(press(d, 1, LIMIT), "Site limit: 30 min");
    assert_eq!(press(d, 1, CALL), "Call site: on");
    let s = d.kept();
    assert!(s.health.own_off_sites.matches("video.example") && s.health.limits[0].site && s.health.calls.has(true, "video.example"));
    assert!(!s.health.regular_except.matches(&exe()) && !s.health.calls.has(false, &exe()));
    // The page shows the same.
    drop(w);
    d.win.mouse.set((5, 5));
    d.run(12 * SECOND);
    assert!(panel(d).is_none());
    d.open_settings();
    d.live(|l| assert!(l.get_regular_site_rules().contains("video.example")));
});

scenario!(the_first_row_is_about_everything, closed |d| {
    d.prepare(|s| {
        on(s);
        s.focus.list_mut().add(countlet_core::focus::Target { site: false, name: "a.exe".into(), title: "A".into() });
    });
    d.open();
    drop(open(d));
    assert_eq!(press(d, 0, 0), "Shape: disc");
    assert_eq!(d.kept().shape, Shape::Disc);
    assert_eq!(press(d, 0, 2), "Do not disturb: on");
    assert!(matches!(d.kept().health.paused_until, Some(Pause::Until(t)) if t > d.win.utc() + 59 * 60_000));
    assert_eq!(press(d, 0, 2), "Do not disturb: off");
    panel(d).unwrap().invoke_pressed(0, 1);
    d.until("the target runs", || {
        let mut on = false;
        d.open_settings();
        d.live(|l| on = l.get_focus_on());
        on
    });
    assert!(panel(d).is_none());
    d.close_settings();
    d.run(SECOND);
    drop(open(d));
    assert!(button(d, 0, 1).on);
    panel(d).unwrap().invoke_pressed(0, 3);
    d.run(SECOND);
    assert!(d.app().stage.is_hidden() && !d.kept().ticklet && panel(d).is_none());
});

scenario!(snapping_ends_and_begins_for_this_app, closed |d| {
    d.prepare(|s| {
        on(s);
        s.snap.place = Place::TitleBar;
    });
    d.open();
    front(d, bar());
    let sits = || d.app().stage.seat.is_taken();
    assert!(sits());
    let w = open(d);
    assert!(w.get_snapped() && w.get_asks_fit());
    drop(w);
    assert_eq!(press(d, 1, SNAPPING), "Snapping: off");
    d.run(SECOND);
    assert!(!sits() && d.kept().snap.is_excepted(&exe()));
    front(d, bar());
    d.run(5 * SECOND);
    assert!(!sits(), "it stays away");
    if panel(d).is_none() {
        drop(open(d));
    }
    panel(d).unwrap().invoke_pressed(1, SNAPPING);
    d.run(2 * SECOND);
    assert!(sits() && !d.kept().snap.is_excepted(&exe()));
});

scenario!(fits_is_asked_over_a_title_bar_too, closed |d| {
    d.prepare(on);
    d.open();
    d.win.full_bar.set(true);
    front(d, None);
    assert!(!open(d).get_asks_fit(), "far away from it");
    let r = d.app().stage.body.shape();
    d.drag((WINDOW.x + 700 - r.x, WINDOW.y + 16 - r.y - r.h / 2));
    d.run(SECOND);
    let w = open(d);
    assert!(!w.get_snapped() && w.get_asks_fit());
    w.invoke_fits(true);
    drop(w);
    d.run(SECOND);
    assert!(d.app().stage.seat.is_taken() && panel(d).is_none());
});

scenario!(the_app_stays_the_same_and_keeps_the_keyboard, closed |d| {
    d.prepare(on);
    d.open();
    front(d, None);
    let before = d.win.others();
    let about = open(d).get_about();
    assert_eq!((d.win.taken.get(), d.win.front()), (0, Some(before)));
    d.win.show_above(WINDOW, None);
    d.news(News::Front(d.win.others().0 as isize));
    d.run(SECOND);
    assert_eq!(panel(d).unwrap().get_about(), about);
    // A click on TickLet itself, and one elsewhere.
    d.win.mouse.set((5, 5));
    d.win.button.set(true);
    d.run(SECOND);
    assert!(panel(d).is_none());
    d.win.button.set(false);
});

scenario!(esc_closes_the_panel_and_belongs_to_the_app_again, |d| {
    front(d, None);
    assert!(!d.win.esc_ours.get());
    drop(open(d));
    assert!(d.win.esc_ours.get(), "the app in front has the keyboard, so Windows has to give the key");
    d.news(News::Hotkey(ESC));
    assert!(panel(d).is_none());
    assert!(!d.win.esc_ours.get());
    // However else it closes, the key is free too.
    drop(open(d));
    assert!(d.win.esc_ours.get());
    d.win.mouse.set((5, 5));
    d.run(12 * SECOND);
    assert!(panel(d).is_none() && !d.win.esc_ours.get());
    // A press that was still on its way does nothing.
    d.news(News::Hotkey(ESC));
    assert!(panel(d).is_none());
});

scenario!(without_tracking_the_buttons_say_what_they_need, |d| {
    front(d, None);
    drop(open(d));
    assert_eq!(button(d, 0, 1).name, "Target: needs tracking");
    assert_eq!(button(d, 1, TRACKING).name, "Tracking: needs usage tracking");
    assert!(!button(d, 1, ALERTS).usable && button(d, 1, CALL).usable && button(d, 1, SNAPPING).usable);
});

scenario!(the_empty_desktop_has_no_row, |d| {
    let w = open(d);
    assert_eq!((w.get_everywhere().row_count(), w.get_here().row_count(), w.get_about().as_str()), (4, 0, ""));
});

scenario!(the_question_names_the_app_it_sits_in, closed |d| {
    d.prepare(|s| {
        on(s);
        s.snap.follow = false;
    });
    d.open();
    front(d, bar());
    assert_eq!(open(d).get_fits_in(), "", "it sits in the app that the panel is about");
    d.win.mouse.set((5, 5));
    d.run(12 * SECOND);
    d.win.show_above(Rect { y: 400, ..WINDOW }, None);
    d.news(News::Front(d.win.others().0 as isize));
    d.run(SECOND);
    assert!(d.app().stage.seat.is_taken());
    assert_ne!(open(d).get_fits_in(), "");
});
