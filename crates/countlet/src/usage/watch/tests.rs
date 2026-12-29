use super::*;
use crate::{usage::store::RunInfo, win::clock};
use countlet_core::{alerts::Alert, focus::FocusNotice, settings::Limit, usage::Period};
use std::cell::RefCell;

#[test]
fn a_focus_is_followed_until_its_end() {
    let told = std::rc::Rc::new(RefCell::new(Vec::new()));
    let said = told.clone();
    let (_order, orders) = std::sync::mpsc::channel();
    let mut t = Thread::new(HWND::default(), PathBuf::new(), move |r| said.borrow_mut().push(r), orders, Default::default());
    t.ready = true;
    // Whoever runs the tests may be on a call just now.
    t.health.passes.insert(Alert::Focus);
    let to = |exe: &str| App { pid: 1, exe: exe.into(), opened: Some(1) };
    let list = |mins| {
        let mut l = FocusList { mins, away_secs: 0, ..Default::default() };
        l.add(countlet_core::focus::Target { site: false, name: "a.exe".into(), title: "A".into() });
        l
    };
    t.begin_focus(None);
    assert!(told.take().is_empty(), "there was none");
    t.begin_focus(Some(list(60)));
    assert!(matches!(told.take()[..], [Report::Focus(Some(_))]));
    let see = |t: &mut Thread<_>, exe: &str| {
        t.watcher.front(&to(exe), || exe.into(), false, now().at);
        t.attend();
        std::thread::sleep(std::time::Duration::from_millis(3));
        t.attend();
    };
    see(&mut t, "a.exe");
    assert!(told.take().is_empty(), "nobody is reminded of what they do");
    see(&mut t, "b.exe");
    assert!(matches!(told.take().first(), Some(Report::FocusNotice(FocusNotice::Away { .. }, _))));
    // A look into CountLet, for example at the focus itself, is not away from it.
    t.begin_focus(Some(list(60)));
    see(&mut t, "a.exe");
    told.take();
    let own = App { pid: std::process::id(), exe: "CountLet.exe".into(), opened: Some(1) };
    t.watcher.front(&own, || "CountLet".into(), false, now().at);
    t.attend();
    std::thread::sleep(std::time::Duration::from_millis(3));
    t.attend();
    assert!(told.take().is_empty());
    t.begin_focus(Some(list(0)));
    told.take();
    t.attend();
    assert!(matches!(told.take()[..], [Report::FocusNotice(FocusNotice::Over { .. }, _), Report::Focus(None)]));
    assert!(t.focus.is_none());
}

#[test]
fn a_break_belongs_to_no_app() {
    let (_order, orders) = std::sync::mpsc::channel();
    let mut t = Thread::new(HWND::default(), PathBuf::new(), |_| {}, orders, Default::default());
    t.ready = true;
    t.watcher.front(&App { pid: 1, exe: "a.exe".into(), opened: Some(1) }, || "A".into(), false, now().at);
    t.take_break(true);
    assert_eq!(t.watcher.exe(), None);
    // Whatever window comes to the front meanwhile.
    t.look();
    assert_eq!(t.watcher.exe(), None);
    t.take_break(false);
    assert!(!t.in_break);
}

/// TickLet goes on counting by itself, so it hears only of what it could not know.
#[test]
fn a_reminder_that_has_not_moved_is_told_once() {
    use countlet_core::{ahead::Ahead, care::Front, settings::HealthSettings};
    let told = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let (_order, orders) = std::sync::mpsc::channel();
    let t = told.clone();
    let tell = move |r| {
        if let Report::Ahead(a) = r {
            t.borrow_mut().push(a);
        }
    };
    let mut t = Thread::new(HWND::default(), "none".into(), tell, orders, Default::default());
    let health = HealthSettings { on: true, regular_on: true, break_on: true, ..Default::default() };
    t.mind(health.clone());
    let app = |name: &str| Front { exe: name.into(), counted: true, site: None };
    t.care.front(app("a.exe"), now().at.up);
    (0..3).for_each(|_| t.tell_ahead());
    assert_eq!(told.borrow().len(), 1);
    let whole = |ms: Option<i64>, all: i64| ms.is_some_and(|ms| (all - 1000..=all).contains(&ms));
    assert!(whole(told.borrow()[0].regular, 30 * 60_000) && whole(told.borrow()[0].rest, 50 * 60_000), "{told:?}");
    // Nobody is there any more, and then no reminder is wanted.
    t.care.stop(now().at.up);
    t.tell_ahead();
    t.mind(HealthSettings::default());
    assert_eq!(told.borrow()[1..], [Ahead::default()]);
}

/// Such as when CountLet opens with Windows: only the desktop is there, so there is nothing to write.
#[test]
fn earlier_use_counts_even_if_no_app_is_in_front_at_first() {
    let dir = crate::scratch::folder("early");
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("usage.db");
    let limit = Limit { site: false, name: "a.exe".into(), title: "A".into(), mins: 15, ..Default::default() };
    let (_order, orders) = std::sync::mpsc::channel();
    let mut t = Thread::new(HWND::default(), path.clone(), |_| {}, orders, Default::default());
    t.day = clock::day_start();
    t.count_today(now());
    assert!(!path.exists(), "looking makes no file");

    let run = RunInfo { id: 1, exe: "A.exe".into(), name: "A".into(), opened: 0, closed: None };
    let used = Period { key: 1, start: t.day, stop: t.day + 1000, run: Some(1), ended: Ended::Switched };
    Store::open(&path).unwrap().write(&[run], &[used], &[], &[]).unwrap();
    t.count_today(now());
    assert_eq!(t.care.spent(&limit, now().at.up), 1000);

    // While the file cannot be read, it stays to be done.
    (t.store, t.stale) = (None, false);
    t.path = dir.clone();
    t.count_today(now());
    assert!(t.stale);
    drop(t);
    std::fs::remove_dir_all(dir).ok();
}

/// Windows gives the number of a closed window to another one, which must not get its website.
#[test]
fn a_closed_window_of_a_browser_is_forgotten_with_the_next_saving() {
    use countlet_core::browser::{Page, Shown};
    let (_order, orders) = std::sync::mpsc::channel();
    let mut t = Thread::new(HWND::default(), PathBuf::new(), |_| {}, orders, Default::default());
    // The connection is still there, so only the window itself tells that it is gone.
    let (there, closed) = (unsafe { GetDesktopWindow() }.0 as isize, 1);
    for (window, number) in [(closed, 7), (there, 8)] {
        let page = Page::Shown(Shown::Site("a.org".into()));
        t.browsers.heard(there, "chrome.exe", Some((page, Some(number))));
        t.browsers.is_shown_in(window, "chrome.exe");
    }
    assert!(t.browsers.site_in(closed).is_some());
    t.timer(WRITE);
    assert_eq!((t.browsers.site_in(closed), t.browsers.site_in(there)), (None, Some("a.org")));
}

/// Right after the start it only assumes a call, so that nothing is covered by mistake.
#[test]
fn a_break_is_not_said_to_wait_for_a_call_that_nobody_knows_of() {
    use countlet_core::{call::CallNotice, settings::HealthSettings};
    let told = std::rc::Rc::new(RefCell::new(Vec::new()));
    let (_order, orders) = std::sync::mpsc::channel();
    let said = told.clone();
    let tell = move |r| {
        if let Report::CallNotice(n) = r {
            said.borrow_mut().push(n);
        }
    };
    let mut t = Thread::new(HWND::default(), PathBuf::new(), tell, orders, Default::default());
    t.ready = true;
    let health = HealthSettings { on: true, break_on: true, break_mins: 0, quiet_on: false, ..Default::default() };
    t.care.set(health.clone());
    t.health = health;
    t.watcher.front(&App { pid: 1, exe: "a.exe".into(), opened: Some(1) }, || "A".into(), false, now().at);
    let mut look = |call: fn() -> Option<bool>| {
        t.call = call;
        for _ in 0..3 {
            t.attend();
            std::thread::sleep(std::time::Duration::from_millis(3));
        }
        told.take()
    };
    assert_eq!(look(|| None), []);
    assert_eq!(look(|| Some(true)), [CallNotice::BreakDue], "but of one that goes on");
}
