//! Pictures of the whole app as it is, for the eye: `cargo test -p countlet gallery -- --ignored`, into target/pictures.

use super::desk::{alone, Desk, MINUTE, PAGES};
use crate::{win::pretend::TASKBAR, Live};
use slint::ComponentHandle;
use countlet_core::{focus::Target, settings::{Limit, Settings}};

/// Someone who uses everything.
fn full(s: &mut Settings) {
    (s.usage.on, s.health.on, s.health.break_on, s.health.regular_on) = (true, true, true, true);
    (s.health.sleep.on, s.health.sleep.gray) = (true, true);
    let limit = |name: &str, site| Limit { site, name: name.into(), title: name.into(), mins: 60, ..Default::default() };
    s.health.limits = vec![limit("Game", false), limit("video.example", true)];
    let list = s.focus.list_mut();
    list.name = "Study".into();
    for (site, name) in [(false, "Word"), (true, "docs.example"), (true, "wiki.example/physics")] {
        list.add(Target { site, name: name.to_lowercase(), title: name.into() });
    }
    s.snap.spots.insert("chrome.exe#1".into(), Default::default());
    s.snap.set_level("chrome.exe#1", countlet_core::finding::Level::Ask);
    s.snap.set_level("notepad.exe", countlet_core::finding::Level::Positions);
    s.snap.set_level("game.exe", countlet_core::finding::Level::Hand);
    s.health.quiet_apps = countlet_core::rules::Rules::new(countlet_core::rules::Kind::Apps, "zoom.exe\ngame*");
}

fn take(d: &Desk, name: &str, size: (u32, u32), l: impl Fn(&Live)) {
    for (theme, look) in [(2, "dark"), (1, "light")] {
        d.live(|l| l.invoke_choose_theme(theme));
        d.live(&l);
        d.run(MINUTE / 60);
        d.picture(&format!("app-{name}-{look}"), size);
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn every_page() {
    alone(concat!(module_path!(), "::every_page"), |d| {
        d.prepare(full);
        d.open();
        d.open_settings();
        d.live(|l| l.invoke_toggle_run());
        d.run(8 * MINUTE);
        for page in PAGES {
            d.app().views.open_page(page);
            take(d, &format!("{page:?}").to_lowercase(), (860, 690), |_| {});
        }
        // Their lower ends.
        for page in [crate::PageName::General, crate::PageName::Ticklet, crate::PageName::Alerts, crate::PageName::Reminders] {
            d.app().views.open_page(page);
            d.settle();
            d.scroll_down();
            take(d, &format!("{page:?}-below").to_lowercase(), (860, 690), |_| {});
        }
        d.live(|l| l.invoke_set_usage(false));
        for page in [crate::PageName::General, crate::PageName::Reminders, crate::PageName::Focus] {
            d.app().views.open_page(page);
            take(d, &format!("{page:?}-off").to_lowercase(), (860, 690), |_| {});
        }
        d.live(|l| l.invoke_turn_ticklet(false));
        d.app().views.open_page(crate::PageName::General);
        take(d, "general-hidden", (860, 690), |_| {});
        d.live(|l| l.invoke_freeze(1));
        take(d, "general-frozen", (860, 690), |_| {});
        d.live(|l| l.invoke_freeze(0));
        d.live(|l| l.invoke_turn_ticklet(true));
        d.live(|l| l.invoke_set_usage(true));
        let connect = |on| d.app().views.settings.borrow().as_ref().unwrap().set_connecting(on);
        connect(true);
        take(d, "connect", (860, 690), |_| {});
        connect(false);
        let log = |on| d.app().views.settings.borrow().as_ref().unwrap().set_showing_log(on);
        let calls = |on| d.app().views.settings.borrow().as_ref().unwrap().set_calling(on);
        let settings = || d.app().views.settings.borrow().as_ref().unwrap().clone_strong();
        settings().set_chatting(true);
        take(d, "chats", (860, 690), |_| {});
        settings().set_chatting(false);
        settings().set_placing(true);
        take(d, "pages", (860, 690), |_| {});
        settings().set_placing(false);
        settings().set_snapping(true);
        take(d, "snap-apps", (860, 690), |_| {});
        settings().set_snapping(false);
        for topic in 0..10 {
            d.live(|l| l.invoke_explain(topic));
            take(d, &format!("note-{topic}"), (860, 690), |_| {});
            d.live(|l| l.invoke_explained(false));
        }
        d.live(|l| l.invoke_set_finding(3));
        take(d, "note-ask", (860, 690), |_| {});
        d.live(|l| l.invoke_explained(false));
        calls(true);
        take(d, "calls", (860, 690), |_| {});
        calls(false);
        log(true);
        take(d, "log", (860, 690), |_| {});
        log(false);
        d.app().views.open_page(crate::PageName::Alerts);
        d.live(|l| l.invoke_open_alert(0));
        take(d, "alert", (860, 690), |_| {});
        d.live(|l| l.invoke_open_alert(2));
        take(d, "alert-break", (860, 690), |_| {});
        d.live(|l| l.invoke_close_alert());
        d.live(|l| l.invoke_place_seat(30));
        take(d, "seated", (860, 690), |_| {});
        d.live(|l| l.invoke_place_seat(-1));
        d.live(|l| l.invoke_choose_shape(1));
        take(d, "disc", (860, 690), |_| {});
        d.live(|l| l.invoke_choose_shape(0));
        d.app().views.open_page(crate::PageName::Help);
        let answers = |group, asked| {
            let s = d.app().views.settings.borrow().as_ref().unwrap().clone_strong();
            s.global::<crate::Answers>().set_group(group);
            s.global::<crate::Answers>().set_asked(asked);
        };
        for group in 0..4 {
            for asked in 0..6 {
                answers(group, asked);
                d.run(3 * MINUTE / 60);
                d.picture(&format!("answer-{group}-{asked}"), if asked % 2 == 0 { (860, 960) } else { (620, 960) });
            }
        }
        answers(0, -1);
        // The largest and the lowest.
        for page in PAGES {
            d.app().views.open_page(page);
            let name = format!("{page:?}").to_lowercase();
            d.picture(&format!("app-{name}-wide"), (1400, 900));
            d.picture(&format!("app-{name}-low"), (860, 480));
        }
    });
}

/// Every example at some moments, and the tour.
#[test]
#[ignore = "makes pictures to look at"]
fn examples() {
    use crate::{DemoKind::*, TourKind};
    alone(concat!(module_path!(), "::examples"), |d| {
        d.open();
        d.open_settings();
        for demo in [Click, Snap, Fit, Panel, Size, Usage, Limit, Rest, Target, Sleep, Call, Quiet, Taskbar, Away, Typing, Hidden, Freeze, Ai, Keys, Web] {
            for (i, at) in [1.5, 2.1, 3.1, 5.3, 6.5].into_iter().enumerate() {
                d.live(|l| {
                    l.set_demo_still(at);
                    l.set_demo(demo);
                });
                d.live(|l| l.invoke_choose_theme(1 + i as i32 % 2));
                d.run(MINUTE / 60);
                d.picture(&format!("demo-{demo:?}-{i}").to_lowercase(), (860, 690));
            }
        }
        d.live(|l| l.set_demo(None));
        for (name, kind, step) in [("start", TourKind::Whole, 0), ("news", TourKind::News, 0), ("step", TourKind::Whole, 4), ("end", TourKind::Whole, 12)] {
            take(d, &format!("tour-{name}"), (860, 690), |l| {
                l.set_tour(kind);
                l.set_tour_step(step);
            });
        }
    });
}

#[test]
#[ignore = "makes pictures to look at"]
fn small_windows() {
    alone(concat!(module_path!(), "::small_windows"), |d| {
        d.prepare(full);
        d.open();
        d.app().dialogs.open_panel();
        d.live(|l| l.invoke_toggle_run());
        d.run(8 * MINUTE);
        take(d, "panel", (384, 524), |_| {});
        d.live(|l| l.invoke_set_usage(false));
        take(d, "panel-off", (384, 420), |_| {});
        d.live(|l| l.invoke_turn_ticklet(false));
        take(d, "panel-hidden", (384, 420), |_| {});
        d.live(|l| l.invoke_freeze(2));
        take(d, "panel-frozen", (384, 420), |_| {});
        d.live(|l| l.invoke_freeze(0));
        d.live(|l| l.invoke_turn_ticklet(true));
        d.live(|l| l.invoke_set_usage(true));
        d.call(true);
        take(d, "panel-call", (384, 524), |_| {});
        d.call(false);
        d.app().dialogs.open_panel();
        d.win.mouse.set((1700, TASKBAR.y + 10));
        d.app().dialogs.open_menu();
        d.settle();
        let m = d.menu().unwrap();
        let size = (m.get_wide() as u32, m.get_high() as u32);
        d.picture("app-menu", size);
    });
}

/// The settings window as narrow as it can be.
#[test]
#[ignore = "makes pictures to look at"]
fn narrow_pages() {
    alone(concat!(module_path!(), "::narrow_pages"), |d| {
        d.prepare(full);
        d.open();
        d.open_settings();
        for page in PAGES {
            d.app().views.open_page(page);
            d.settle();
            take(d, &format!("{page:?}-narrow").to_lowercase(), (620, 690), |_| {});
        }
    });
}

/// TickLet on its way to a reminder.
#[test]
#[ignore = "makes pictures to look at"]
fn to_a_reminder() {
    use crate::{usage::Report, win::hub::News};
    alone(concat!(module_path!(), "::to_a_reminder"), |d| {
        d.prepare(full);
        d.open();
        d.open_settings();
        d.app().views.open_page(crate::PageName::Ticklet);
        d.live(|l| l.invoke_choose_mode(3));
        d.news(News::Usage(Report::Ahead(countlet_core::ahead::Ahead { regular: None, rest: Some(32 * 60_000) })));
        take(d, "to-break", (860, 690), |_| {});
        d.app().stage.saved.set(|s| s.health.regular_on = false);
        d.live(|l| l.invoke_choose_mode(2));
        take(d, "to-reminder-off", (860, 690), |_| {});
        d.live(|l| l.invoke_choose_mode(3));
        d.close_settings();
        d.app().dialogs.open_panel();
        take(d, "to-break-panel", (384, 524), |_| {});
    });
}

/// What opens over a page.
#[test]
#[ignore = "makes pictures to look at"]
fn over_a_page() {
    alone(concat!(module_path!(), "::over_a_page"), |d| {
        d.prepare(full);
        d.open();
        d.open_settings();
        d.app().views.open_page(crate::PageName::Ticklet);
        d.live(|l| l.invoke_choose_ground(2));
        for dark in [true, false] {
            d.live(|l| l.invoke_choose_theme(if dark { 2 } else { 1 }));
            d.live(|l| l.set_mixing(true));
            take(d, if dark { "colours-dark" } else { "colours-light" }, (860, 690), |_| {});
            d.live(|l| l.set_mixing(false));
            d.live(|l| l.set_ring_open(true));
            for (colours, name) in [(false, "designs"), (true, "stages")] {
                d.live(|l| l.set_ring_colours(colours));
                d.live(|l| l.invoke_choose_ring_design(9));
                d.live(|l| l.invoke_choose_ring_set(2));
                take(d, &format!("ring-{name}-{}", if dark { "dark" } else { "light" }), (860, 690), |_| {});
            }
            d.live(|l| l.set_ring_open(false));
            take(d, if dark { "swatches-dark" } else { "swatches-light" }, (860, 690), |_| {});
        }
        d.app().views.open_page(crate::PageName::Position);
        let choices = [("winword.exe", 2), ("code.exe", 1), ("vlc.exe", 5), ("editor.exe", 4), ("notepad.exe", 0), ("spotify.exe", 3), ("excel.exe", 2)];
        d.app().stage.saved.set(|s| {
            for (app, c) in choices {
                s.snap.choose(app, countlet_core::settings::Choice::ALL[c]);
                s.snap.remember(app, 300);
            }
        });
        for dark in [true, false] {
            d.live(|l| l.invoke_choose_theme(if dark { 2 } else { 1 }));
            let name = if dark { "dark" } else { "light" };
            d.app().views.settings.borrow().as_ref().unwrap().set_snapping(true);
            take(d, &format!("snap-apps-{name}"), (860, 690), |_| {});
            d.live(|l| l.invoke_pick_snap_app(1));
            d.live(|l| l.invoke_pick_snap_app(3));
            take(d, &format!("snap-apps-picked-{name}"), (640, 500), |_| {});
            d.app().views.settings.borrow().as_ref().unwrap().set_snapping(false);
        }
    });
}
