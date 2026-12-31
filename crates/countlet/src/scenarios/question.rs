//! The question where the time on an unknown page of the browser counts.

use super::desk::*;
use crate::{usage::{browsers::Connected, store::KnownApp, AppRow, Report}, win::hub::News, QuestionWindow};
use countlet_core::{
    geometry::Rect,
    settings::{Pause, Settings},
};
use slint::Model;

const BROWSER: Rect = Rect { x: 100, y: 50, w: 1200, h: 800 };

fn begin(d: &Desk, change: impl FnOnce(&mut Settings)) {
    d.prepare(|s| {
        (s.usage.on, s.usage.sites) = (true, true);
        change(s);
    });
    d.open();
    d.win.show_other(BROWSER, None);
}

/// This unknown page is in front, or none.
fn page(d: &Desk, word: Option<&str>) {
    d.news(News::Usage(Report::Unnamed(word.map(|w| (w.to_owned(), d.win.others().0 as isize)))));
    d.settle();
}

fn question(d: &Desk) -> Option<QuestionWindow> {
    d.win.question.borrow().upgrade()
}

fn place(d: &Desk, word: &str) -> Option<String> {
    d.kept().usage.pages.category(word).map(str::to_owned)
}

scenario!(an_unknown_page_is_asked_about_after_a_while, closed |d| {
    begin(d, |_| {});
    page(d, Some("wallet"));
    d.run(9 * SECOND);
    assert!(question(d).is_none(), "too early");
    d.run(2 * SECOND);
    let q = question(d).unwrap();
    assert_eq!((q.get_word().as_str(), q.get_place()), ("wallet", 0));
    let sounds = d.win.rung.get();
    q.invoke_chosen(2);
    assert!(q.get_saved());
    drop(q);
    page(d, None);
    assert!(question(d).is_some(), "the tick can be seen");
    d.run(2 * SECOND);
    assert!(question(d).is_none());
    assert_eq!((place(d, "wallet").as_deref(), d.win.rung.get()), (Some("Settings"), sounds));
});

scenario!(left_alone_it_goes_and_does_not_come_again, closed |d| {
    begin(d, |_| {});
    page(d, Some("wallet"));
    d.run(11 * SECOND);
    let q = question(d).unwrap();
    q.set_open(true);
    drop(q);
    d.run(20 * SECOND);
    assert!(question(d).is_some(), "it waits while the list is open");
    question(d).unwrap().set_open(false);
    d.run(9 * SECOND);
    assert!(question(d).is_none());
    assert_eq!(place(d, "wallet").as_deref(), Some(""), "Miscellaneous, and known from now on");
    page(d, Some("rewards"));
    d.run(11 * SECOND);
    question(d).unwrap().invoke_closed();
    d.settle();
    assert!(question(d).is_none() && place(d, "rewards").is_some());
    page(d, Some("money"));
    d.run(11 * SECOND);
    page(d, None);
    assert!(question(d).is_none() && place(d, "money").is_some(), "the page was left");
});

scenario!(a_page_that_is_left_soon_is_not_asked_about, closed |d| {
    begin(d, |_| {});
    page(d, Some("wallet"));
    d.run(5 * SECOND);
    page(d, None);
    d.run(20 * SECOND);
    assert!(question(d).is_none());
    assert_eq!(place(d, "wallet"), None, "at the next visit");
});

scenario!(it_waits_for_a_later_visit_when_nothing_may_disturb, closed |d| {
    begin(d, |s| s.health.on = true);
    let comes = |d: &Desk| {
        page(d, Some("wallet"));
        d.run(12 * SECOND);
        let there = question(d).is_some();
        page(d, None);
        there
    };
    d.win.in_call.set(true);
    d.news(News::Call(true));
    assert!(!comes(d), "in a call");
    d.win.in_call.set(false);
    d.news(News::Call(false));
    d.win.show_other(Rect::new(0, 0, 1920, 1080), None);
    assert!(!comes(d), "in full screen");
    d.win.show_other(BROWSER, None);
    d.app().tracking.change_care(|h| h.pause(Some(Pause::Restart)));
    assert!(!comes(d), "do not disturb");
    d.app().tracking.change_care(|h| h.pause(None));
    assert_eq!(place(d, "wallet"), None);
    assert!(comes(d));
});

scenario!(a_call_takes_it_away_and_it_comes_again, closed |d| {
    begin(d, |_| {});
    page(d, Some("wallet"));
    d.run(11 * SECOND);
    assert!(question(d).is_some());
    d.win.in_call.set(true);
    d.news(News::Call(true));
    d.run(SECOND);
    assert!(question(d).is_none());
    assert_eq!(place(d, "wallet"), None);
});

scenario!(an_own_name_and_never_again, closed |d| {
    begin(d, |_| {});
    page(d, Some("wallet"));
    d.run(11 * SECOND);
    let q = question(d).unwrap();
    q.invoke_names();
    assert!(q.get_naming());
    page(d, None);
    q.invoke_typed("  ".into());
    assert!(!q.get_saved(), "that is no name");
    q.invoke_typed(" My  money ".into());
    assert!(q.get_saved() && !q.get_naming());
    drop(q);
    d.run(2 * SECOND);
    assert_eq!(place(d, "wallet").as_deref(), Some("My money"));
    page(d, Some("rewards"));
    d.run(11 * SECOND);
    question(d).unwrap().invoke_never();
    d.settle();
    assert!(question(d).is_none() && !d.kept().usage.pages.asks);
});

scenario!(the_limit_of_private_windows, closed |d| {
    begin(d, |s| (s.usage.private, s.health.on) = (true, true));
    d.open_settings();
    d.live(|l| l.invoke_add_limit(2, 0, 45, true));
    let limits = d.kept().health.limits;
    assert_eq!((limits.len(), limits[0].title.as_str(), limits[0].mins), (1, "Private browsing", 45));
    let listed = |d: &Desk| d.live(|l| l.get_private_browsers().iter().map(|e| e.name.to_string()).collect::<Vec<_>>());
    assert!(listed(d).is_empty(), "it is in the list of limits now, and only there");
    d.live(|l| l.invoke_add_limit(2, 0, 20, false));
    assert_eq!(d.kept().health.limits[0].mins, 45, "there is nothing to pick");
    // One browser alone, besides that for all.
    let edge = Connected { exe: "msedge.exe".into(), ..Default::default() };
    d.news(News::Usage(Report::Browsers(vec![edge])));
    assert_eq!(listed(d), ["Microsoft Edge"]);
    // Others that are on this computer can be chosen before anything is connected.
    let app = |exe: &str| AppRow { app: KnownApp { exe: exe.into(), name: exe.into() }, recorded: false };
    d.app().tracking.known.apps.replace(vec![app("Chrome.exe"), app("firefox.exe"), app("word.exe")]);
    d.app().views.fill();
    assert_eq!(listed(d), ["Firefox", "Google Chrome (not connected)", "Microsoft Edge"]);
    d.app().tracking.known.apps.take();
    d.app().views.fill();
    d.live(|l| l.invoke_add_limit(2, 0, 10, true));
    assert!(listed(d).is_empty());
    let limits = d.kept().health.limits;
    assert_eq!((limits.len(), limits[1].name.as_str(), limits[1].mins), (2, "private:msedge.exe", 10));
    let rows = d.live(|l| l.get_limits().iter().map(|r| r.name.to_string()).collect::<Vec<_>>());
    assert_eq!(rows, ["Private browsing in all browsers", "Private browsing in Microsoft Edge"]);
    d.live(|l| l.invoke_remove_limit(1));
    d.live(|l| l.invoke_remove_limit(0));
    assert!(d.kept().health.limits.is_empty());
    assert_eq!(listed(d), ["All browsers together", "Microsoft Edge"], "without a limit it can be picked again");
});

scenario!(the_list_of_ai_chats, closed |d| {
    begin(d, |s| s.usage.ai.on = true);
    d.open_settings();
    d.live(|l| {
        assert_eq!(l.get_chats_text(), "Claude, ChatGPT, Gemini");
        assert!(!l.invoke_add_chat("not a website".into()) && l.invoke_add_chat("https://Chat.example/x".into()));
        l.invoke_turn_chat(0, false);
        assert_eq!(l.get_chats_text(), "ChatGPT, Gemini, chat.example");
        l.invoke_turn_chat(5, false);
        assert_eq!(l.get_chats_text(), "ChatGPT, Gemini");
    });
});
