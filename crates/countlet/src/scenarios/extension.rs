//! The window of the browser extension, as far as CountLet is concerned. The browser here is made up.

use super::{desk::*, usage::{find_recorder, recorder}};
use crate::win::{hub::News, link::Word};
use countlet_core::{
    browser::PRIVATE_KEY,
    extension::{Answer, Asked, Here, Request, Status, What},
    settings::{Limit, Pause, Settings},
};
use windows::Win32::{
    Foundation::{LPARAM, WPARAM},
    System::DataExchange::COPYDATASTRUCT,
    UI::WindowsAndMessaging::*,
};

const RELAY: isize = 77;

fn all_on(s: &mut Settings) {
    (s.usage.on, s.usage.sites, s.usage.private, s.health.on) = (true, true, true, true);
}

fn open(d: &Desk, change: impl FnOnce(&mut Settings)) {
    d.prepare(change);
    d.use_real_clock();
    d.open();
}

/// The browser says what it has in front.
fn shows(said: &str) {
    let text = [b"chrome.exe\n", said.as_bytes()].concat();
    let c = COPYDATASTRUCT { dwData: 0x436F_756E, cbData: text.len() as u32, lpData: text.as_ptr() as _ };
    unsafe { SendMessageW(recorder(), WM_COPYDATA, Some(WPARAM(RELAY as usize)), Some(LPARAM(&raw const c as isize))) };
}

fn ready(d: &Desk, said: &str) {
    d.until("it records", || find_recorder().is_some());
    shows(said);
}

fn ask(d: &Desk, request: Request) -> Answer {
    let id = d.win.replies.borrow().len() as u32 + 1;
    d.news(News::Extension(RELAY, Word::Asked(Asked { id, request })));
    d.until("there is an answer", || d.win.replies.borrow().len() as u32 >= id);
    let (relay, r) = d.win.replies.borrow().last().cloned().unwrap();
    assert_eq!((relay, r.id), (RELAY, id));
    r.answer
}

fn here(d: &Desk, request: Request) -> Here {
    match ask(d, request) {
        Answer::Here(h) => *h,
        other => panic!("{other:?}"),
    }
}

fn press(d: &Desk, name: &str, what: What) -> Here {
    here(d, Request::Press { name: name.into(), what })
}

fn status(d: &Desk) -> Status {
    d.win.statuses.borrow().last().cloned().unwrap()
}

const SITE: &str = r#"{"is":"site","site":"shop.example"}"#;
const PAGE: &str = r#"{"is":"page","page":"wallet","window":3}"#;

scenario!(each_button_writes_the_list_of_the_settings, closed |d| {
    open(d, all_on);
    ready(d, SITE);
    let name = "shop.example";
    assert_eq!(press(d, name, What::Limit).time_limit.text, "30 min");
    assert_eq!(d.kept().health.limits[0].name, name);
    assert!(!press(d, name, What::Alerts).alerts.on && d.kept().health.own_off_sites.matches(name));
    assert_eq!(press(d, name, What::Call).call.map(|c| c.on), Some(true));
    assert!(d.kept().health.calls.has(true, name) && status(d).calls.contains(&name.to_owned()));
    let h = press(d, name, What::Tracking);
    assert_eq!((h.ms, h.tracking.on, h.alerts.usable, h.time_limit.usable), (None, false, false, false));
    assert!(d.kept().usage.hidden_sites.matches(name));
    let h = press(d, name, What::Tracking);
    assert_eq!((h.tracking.on, h.time_limit.text.as_str()), (true, "30 min"), "the limit was kept");
});

scenario!(a_wish_for_another_website_changes_nothing, closed |d| {
    open(d, all_on);
    ready(d, SITE);
    let before = d.kept();
    for name in ["other.example", "page:wallet", PRIVATE_KEY] {
        assert_eq!(ask(d, Request::Press { name: name.into(), what: What::Tracking }), Answer::Gone {}, "{name}");
        assert_eq!(ask(d, Request::Here { name: name.into() }), Answer::Gone {}, "{name}");
    }
    shows(r#"{"is":"nothing"}"#);
    assert_eq!(ask(d, Request::Press { name: "shop.example".into(), what: What::Limit }), Answer::Gone {});
    assert_eq!(d.kept(), before);
});

scenario!(a_browser_page_has_its_own_limit_and_not_its_category, closed |d| {
    open(d, all_on);
    ready(d, PAGE);
    let h = here(d, Request::Counts { name: "page:wallet".into(), category: "Money".into() });
    assert_eq!((h.title.as_str(), h.counts_as.as_deref(), h.call), ("Wallet page", Some("Money"), None));
    assert_eq!(press(d, "page:wallet", What::Limit).time_limit.text, "30 min");
    let limits = d.kept().health.limits;
    assert_eq!((limits.len(), limits[0].name.as_str(), limits[0].title.as_str()), (1, "page:wallet", "Wallet page"));
    assert!(status(d).categories.contains(&"Money".to_owned()));
});

scenario!(private_windows_are_one_entry, closed |d| {
    open(d, all_on);
    ready(d, r#"{"is":"private"}"#);
    let h = press(d, PRIVATE_KEY, What::Limit);
    assert_eq!((h.title.as_str(), h.time_limit.text.as_str(), h.call, h.counts_as), ("Private browsing", "30 min", None, None));
    assert!(!press(d, PRIVATE_KEY, What::Tracking).tracking.on);
    let kept = d.kept();
    assert!(!kept.usage.private && kept.health.limits.len() == 1 && !status(d).private, "the limit is kept");
    assert_eq!(ask(d, Request::Here { name: PRIVATE_KEY.into() }), Answer::Gone {}, "nothing is known of it now");
    assert_eq!(ask(d, Request::Private { on: true }), Answer::Done {});
    assert!(d.kept().usage.private);
});

scenario!(more_time_and_no_limit_for_today, closed |d| {
    open(d, |s| {
        all_on(s);
        s.health.set_limit(Limit { site: true, name: "shop.example".into(), title: "shop.example".into(), mins: 1, pause: true, ..Default::default() });
    });
    ready(d, SITE);
    let name = || "shop.example".to_owned();
    let limit = here(d, Request::Here { name: name() }).limit.unwrap();
    assert_eq!((limit.at, limit.free), (60_000, false));
    let more = here(d, Request::More { name: name() }).limit.unwrap();
    assert!(more.at >= 15 * 60_000 && more.at < 16 * 60_000, "{more:?}");
    assert!(here(d, Request::Free { name: name() }).limit.unwrap().free);
    assert!(d.kept().health.limits[0].free_until.is_some());
});

scenario!(a_rule_of_the_user_is_not_broken, closed |d| {
    open(d, |s| {
        all_on(s);
        s.usage.hidden_sites = countlet_core::rules::Rules::new(countlet_core::rules::Kind::Sites, "*shop*\n");
    });
    ready(d, SITE);
    let h = press(d, "shop.example", What::Tracking);
    assert!(!h.tracking.on && h.note.is_some_and(|n| n.contains("rules")));
    assert_eq!(d.kept().usage.hidden_sites.text(), "*shop*\n");
});

scenario!(turn_on_changes_only_usage_tracking, closed |d| {
    open(d, |s| {
        all_on(s);
        s.health.stops_tracking = true;
        s.health.pause(Some(Pause::Restart));
    });
    d.app().saved.settings().borrow_mut().health.pause(Some(Pause::Restart));
    d.app().tracking.sync();
    d.app().saved.changed();
    assert_eq!((status(d).tracking, status(d).until.as_deref()), (false, Some("until restart")));
    assert_eq!(ask(d, Request::Day {}), Answer::Gone {});
    assert_eq!(ask(d, Request::Track {}), Answer::Done {});
    assert_eq!((status(d).tracking, status(d).until), (true, None));
    assert!(d.kept().health.paused_until.is_some(), "Do not disturb goes on");
    d.app().tracking.freeze(Some(Pause::Restart));
    assert_eq!(status(d).frozen.as_deref(), Some("until restart"));
    ask(d, Request::Resume {});
    assert_eq!(status(d).frozen, None);
});

scenario!(a_call_site_protects_without_tracking, closed |d| {
    open(d, |s| s.usage.sites = true);
    let name = "talk.example".to_owned();
    assert_eq!(ask(d, Request::Here { name: name.clone() }), Answer::Gone {}, "tracking is off");
    assert_eq!(ask(d, Request::Press { name: name.clone(), what: What::Limit }), Answer::Gone {});
    assert_eq!(press(d, &name, What::Call).call.map(|c| c.on), Some(true));
    assert!(status(d).calls.contains(&name));
    d.news(News::Extension(RELAY, Word::Call(true)));
    d.settle();
    assert!(crate::win::call::is_on() && status(d).in_call);
    // That browser is not there, so it cannot keep a call going.
    d.run(6 * SECOND);
    assert!(!crate::win::call::is_on() && !status(d).in_call);
});

scenario!(the_websites_of_the_day, closed |d| {
    open(d, all_on);
    ready(d, SITE);
    let Answer::Day(day) = ask(d, Request::Day {}) else { panic!("no day") };
    assert!(day.sites.len() <= 5);
    let told = d.win.statuses.borrow().len();
    d.news(News::Extension(RELAY, Word::Hello));
    d.settle();
    assert_eq!(d.win.statuses.borrow().len(), told + 1, "a new browser hears how CountLet stands");
});
