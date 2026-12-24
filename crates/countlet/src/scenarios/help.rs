//! What is said when a component fails, and the reports to the developer.

use super::desk::{scenario, Desk, SECOND};
use crate::{diag, PageName};
use countlet_core::{
    alerts::Alert,
    geometry::Rect,
    health::{Component, Problem, Remedy},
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

scenario!(whoever_wants_no_cards_gets_none, |d| {
    d.open_settings();
    d.live(|l| l.invoke_set_notify_failures(false));
    diag::failed(Problem::SoundPlay, 1);
    d.run(60 * SECOND);
    assert!(d.card().is_none());
    assert_eq!(component(d, Component::Sound).0, 2);
});

scenario!(the_list_tells_what_is_off, |d| {
    d.open_settings();
    assert_eq!((component(d, Component::Usage), component(d, Component::Widget)), ((1, "Off".into()), (0, "Working".into())));
    assert_eq!(component(d, Component::Sound).0, 0);
    for (i, _) in Alert::ALL.iter().enumerate() {
        d.live(|l| l.invoke_open_alert(i as i32));
        d.live(|l| l.invoke_no_sound());
    }
    d.live(|l| l.invoke_set_move_away(false));
    assert_eq!((component(d, Component::Sound).0, component(d, Component::Away).0), (1, 1));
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
    d.live(|l| l.invoke_start_report(3));
    d.win.can_open.set(false);
    d.live(|l| l.invoke_send_report("Hello".into(), "".into()));
    assert_eq!((d.said(), d.live(|l| l.get_report_kind())), ("Couldn't open your browser".into(), 3), "nothing typed is lost");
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
