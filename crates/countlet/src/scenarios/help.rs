//! What is said when a component fails, and the reports to the developer.

use super::desk::{scenario, Desk, SECOND};
use crate::{diag, win::hub::News, PageName, TourKind};
use countlet_core::{
    alerts::Alert,
    geometry::Rect,
    health::{Component, Problem, Remedy},
    settings::Tour,
};
use slint::Model;

fn component(d: &Desk, c: Component) -> (i32, String) {
    let i = Component::ALL.iter().position(|x| *x == c).unwrap();
    let row = d.live(|l| l.get_components().row_data(i)).unwrap();
    (row.state, row.text.to_string())
}

scenario!(every_failure_has_its_words_and_its_remedy, |d| {
    for p in Problem::ALL {
        for _ in 0..3 {
            diag::failed(p, 5);
        }
        d.run(5 * SECOND);
        let Some(card) = d.card() else {
            // The page still shows it.
            d.open_settings();
            assert_eq!(component(d, p.of()), (2, p.title().into()), "{p:?}");
            assert!(!d.live(|l| l.get_health_ok()));
            d.close_settings();
            diag::works(p);
            continue;
        };
        assert_eq!((card.get_name().as_str(), card.get_detail().as_str()), (p.title(), p.detail()), "{p:?}");
        drop(card);
        d.answer_card(true);
        let page = match p.remedy() {
            Remedy::Report => PageName::Help,
            Remedy::Shortcuts => PageName::Shortcuts,
            Remedy::Usage => PageName::Tracking,
        };
        assert_eq!(d.page(), page, "{p:?}");
        if p.remedy() == Remedy::Report {
            let text = d.live(|l| l.get_report_text());
            assert!(text.contains(p.code()) && text.contains("3 times"), "{text}");
        }
        d.close_settings();
        diag::works(p);
        // Until the next card may come.
        d.run(31 * SECOND);
    }
    d.open_settings();
    assert!(d.live(|l| l.get_health_ok()));
});

scenario!(failures_come_one_after_the_other_and_not_over_a_film, |d| {
    diag::failed(Problem::SoundPlay, 1);
    diag::failed(Problem::SettingsSave, 1);
    d.run(5 * SECOND);
    assert_eq!(d.card_name(), Problem::SoundPlay.title());
    d.answer_card(false);
    d.win.show_other(Rect::new(0, 0, 1920, 1080), None);
    d.run(60 * SECOND);
    assert!(d.card().is_none(), "nothing over a film");
    d.win.other.take();
    d.run(31 * SECOND);
    assert_eq!(d.card_name(), Problem::SettingsSave.title());
    d.run(21 * SECOND);
    assert!(d.card().is_none(), "it leaves by itself");
});

scenario!(the_tray_icon_is_looked_for_until_it_is_there, |d| {
    let works = || diag::health().problem(Component::Tray).is_none();
    // The computer is busy, so the icon comes late.
    d.win.tray_window.set(false);
    d.app().tray.check();
    d.run(8 * SECOND);
    assert!(works(), "that is no failure yet");
    d.run(4 * SECOND);
    assert!(!works());
    // It still goes on, and all is well again.
    d.win.tray_window.set(true);
    d.run(6 * SECOND);
    assert!(works());
    assert_eq!(d.win.tray_added.get(), 0);
});

scenario!(a_lost_tray_icon_comes_back_when_the_computer_wakes_up, |d| {
    d.win.tray_icon.set(false);
    d.news(News::Surroundings);
    d.run(2 * SECOND);
    assert!(d.win.tray_added.get() > 0);
    d.win.tray_icon.set(true);
    d.run(SECOND);
    let added = d.win.tray_added.get();
    d.run(60 * SECOND);
    assert_eq!(d.win.tray_added.get(), added, "nothing is asked of Windows any more");
    // Without a taskbar it does not go on for ever.
    d.win.tray_icon.set(false);
    d.news(News::Surroundings);
    d.run(20 * SECOND);
    let added = d.win.tray_added.get();
    d.run(60 * SECOND);
    assert_eq!(d.win.tray_added.get(), added);
});

scenario!(whoever_wants_no_cards_gets_none, |d| {
    d.open_settings();
    d.live(|l| l.invoke_set_notify_failures(false));
    diag::failed(Problem::SoundPlay, 1);
    d.run(60 * SECOND);
    assert!(d.card().is_none());
    assert_eq!(component(d, Component::Sound).0, 2);
});

scenario!(somebody_new_is_welcomed_once, closed |d| {
    let tour = |d: &Desk| d.live(|l| l.get_tour());
    d.open_as_it_is();
    assert_eq!(tour(d), TourKind::Whole);
    let before = d.kept();
    // To the end and back, by the same buttons that the user has.
    for step in 0..14 {
        d.live(|l| l.set_tour_step(step));
        d.run(SECOND);
    }
    d.live(|l| l.set_tour(TourKind::None));
    let after = d.kept();
    assert_eq!((after.usage.clone(), after.health.clone(), after.updates.look), (before.usage, before.health, false), "it turns nothing on");
    assert_eq!(after.tour, Tour::Seen);
    d.close();
    d.open_as_it_is();
    assert!(d.app().views.settings.borrow().is_none());
    d.open_settings();
    assert_eq!(tour(d), TourKind::None);
});

scenario!(whoever_updates_sees_only_what_is_new_and_only_in_the_settings, closed |d| {
    std::fs::create_dir_all(d.settings_file().parent().unwrap()).unwrap();
    std::fs::write(d.settings_file(), r#"{"version": 3, "duration_secs": 600}"#).unwrap();
    d.open_as_it_is();
    assert!(d.app().views.settings.borrow().is_none(), "no window comes by itself");
    d.open_settings();
    assert_eq!((d.live(|l| l.get_tour()), d.kept().duration_secs), (TourKind::News, 600));
});

scenario!(every_example_plays_from_start_to_end, |d| {
    use crate::DemoKind::*;
    d.open_settings();
    for demo in [Click, Snap, Fit, Panel, Size, Usage, Limit, Rest, Target, Sleep, Call, Quiet, Taskbar, Away, Typing, Hidden, Freeze, Ai, Keys, Web] {
        d.live(|l| l.set_demo(demo));
        for _ in 0..10 {
            d.run(SECOND);
            d.draw();
        }
    }
    d.live(|l| l.set_demo(None));
});

scenario!(the_list_tells_what_is_off, |d| {
    d.open_settings();
    assert_eq!((component(d, Component::Usage), component(d, Component::Widget)), ((1, "Off".into()), (0, "Working".into())));
    assert_eq!(component(d, Component::Sound).0, 0);
    for (i, _) in Alert::ALL.iter().enumerate() {
        d.live(|l| l.invoke_open_alert(i as i32));
        d.live(|l| l.invoke_no_sound());
    }
    assert_eq!(component(d, Component::Sound).0, 1);
});

scenario!(an_idea_is_opened_as_a_prepared_issue, |d| {
    d.open_settings();
    d.live(|l| l.invoke_start_report(2));
    assert_eq!(d.live(|l| (l.get_report_kind(), l.get_report_text())), (2, "".into()));
    d.live(|l| l.invoke_send_report("A blue pill & more?".into(), "".into()));
    let opened = d.win.opened.take();
    assert_eq!(opened.len(), 1);
    assert!(opened[0].starts_with("https://github.com/LaughingParrot/CountLet/issues/new?title=Idea"), "{opened:?}");
    assert!(opened[0].contains("A%20blue%20pill%20%26%20more%3F"), "{opened:?}");
    assert_eq!(d.live(|l| l.get_report_kind()), 0, "the sheet is closed");
});

scenario!(private_details_are_shown_as_labels_before_anything_leaves, |d| {
    let user = std::env::var("USERNAME").unwrap();
    d.open_settings();
    d.live(|l| l.invoke_start_report(1));
    let report = d.live(|l| l.get_report_text());
    let typed = format!("It fails in C:\\Users\\{user}\\Desktop, write to me@example.com");
    d.live(|l| l.invoke_send_report(typed.as_str().into(), report.clone()));
    assert_eq!(d.win.opened.take(), Vec::<String>::new(), "the user looks at the text once more");
    let (now, removed) = d.live(|l| (l.get_report_typed(), l.get_report_removed()));
    assert!(!now.contains("me@example.com") && !now.contains(user.as_str()) && !removed.is_empty(), "{now}");
    d.live(|l| l.invoke_send_report(now, report));
    let opened = d.win.opened.take();
    assert!(opened.len() == 1 && !opened[0].contains("example.com") && opened[0].len() < 8000, "{opened:?}");
});

scenario!(the_browser_or_the_clipboard_does_not_answer, |d| {
    d.open_settings();
    d.live(|l| l.invoke_start_report(2));
    d.win.can_open.set(false);
    d.live(|l| l.invoke_send_report("Hello".into(), "".into()));
    assert_eq!((d.said(), d.live(|l| l.get_report_kind())), ("Couldn't open your browser".into(), 2), "nothing typed is lost");
    d.win.clipboard_busy.set(true);
    d.live(|l| l.invoke_copy_report("Hello".into(), "".into()));
    assert_eq!((d.said(), d.live(|l| l.get_copied())), ("The clipboard is busy. Please try again".into(), 0));
    d.win.clipboard_busy.set(false);
    d.live(|l| l.invoke_copy_report("Hello".into(), "".into()));
    assert_eq!((d.win.clipboard.take(), d.live(|l| l.get_copied())), (Some("Hello".into()), 3));
    d.run(3 * SECOND);
    assert_eq!(d.live(|l| l.get_copied()), 0);
});

scenario!(a_question_ends_with_its_window, |d| {
    d.open_settings();
    d.live(|l| l.invoke_clear_log());
    d.close_settings();
    d.open_settings();
    assert_eq!(d.question(), "");
    d.answer(1);
    assert!(!d.log().is_empty(), "an answer without a question does nothing");
    d.live(|l| l.invoke_open_log());
    assert_eq!(d.win.opened.take(), [d.local().join("Logs").display().to_string()]);
    d.live(|l| l.invoke_open_notices());
    assert_eq!(d.said(), "The notices file isn't beside CountLet");
});

scenario!(a_star_is_given_on_the_page_of_the_project, |d| {
    d.open_settings();
    d.live(|l| l.invoke_give_star());
    assert_eq!(d.win.opened.take(), [countlet_core::feedback::PROJECT]);
});

scenario!(whoever_wants_to_help_gets_the_guide, |d| {
    d.open_settings();
    d.live(|l| l.invoke_join());
    assert_eq!(d.win.opened.take(), [countlet_core::feedback::GUIDE]);
    d.win.can_open.set(false);
    d.live(|l| l.invoke_join());
    assert_eq!(d.said(), "Couldn't open your browser");
});

scenario!(the_log_tells_that_all_is_well, |d| {
    let rows = |only| {
        d.live(|l| l.invoke_read_log(only));
        d.live(|l| l.get_log()).iter().map(|r| r.text.to_string()).collect::<Vec<_>>()
    };
    d.open_settings();
    let all = rows(false);
    assert!(["CountLet opened", "TickLet started", "Shortcuts started"].iter().all(|t| all.iter().any(|a| a == t)), "{all:?}");
    assert!(!all.contains(&"Usage tracking started".into()), "it is off");
    d.app().timing.start_or_pause();
    d.run(61 * 60 * SECOND);
    assert_eq!(rows(false)[0], "All components are working");
    assert!(!rows(false).contains(&"Timer or stopwatch started".into()), "nobody wanted that");
    assert!(rows(true).is_empty());
    d.live(|l| l.invoke_set_detailed_log(true));
    d.live(|l| l.invoke_choose_shape(1));
    d.app().timing.start_or_pause();
    let all = rows(false);
    assert!(["The look was changed", "Timer or stopwatch started"].iter().all(|t| all.iter().any(|a| a == t)), "{all:?}");
    diag::failed(Problem::SoundPlay, 5);
    assert_eq!(rows(true), ["Alert sound: the alert sound could not be played (error 5)"]);
    d.live(|l| l.invoke_clear_log());
    d.answer(1);
    assert!(rows(false).is_empty());
});
