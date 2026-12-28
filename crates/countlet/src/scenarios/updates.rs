//! New versions: the question, the look, the news and the installation. No test here goes online.

use super::desk::{scenario, Desk, HOUR, MINUTE, SECOND};
use countlet_core::{
    engine::{Mode, State},
    settings::Settings,
    update::Release,
};

/// Far ahead of every real one.
const NEW: &str = "999.0.0";

fn release(version: &str) -> Option<Release> {
    let digest = "ab".repeat(32);
    let json = format!(
        r#"[{{"tag_name":"v{version}-plants","draft":false,"prerelease":false,"assets":[{{"name":"CountLet-Setup.exe","size":9,"digest":"sha256:{digest}"}}]}}]"#
    );
    Release::parse(json.as_bytes())
}

/// An installed CountLet, and a newer one on GitHub.
fn open(d: &Desk, change: impl FnOnce(&mut Settings)) {
    d.prepare(change);
    d.win.installed.set(true);
    d.win.release.replace(release(NEW));
    d.open();
}

fn looks(s: &mut Settings) {
    (s.updates.look, s.updates.asked) = (true, true);
}

fn installs(s: &mut Settings) {
    looks(s);
    s.updates.install = true;
}

/// The text and the button on the General page.
fn page(d: &Desk) -> (String, String, bool) {
    d.live(|l| (l.get_update_text().into(), l.get_update_button().into(), l.get_update_ready()))
}

scenario!(nothing_goes_online_before_the_user_agrees, closed |d| {
    open(d, |_| {});
    d.run(HOUR);
    assert_eq!((d.win.lookups.get(), d.kept().updates.asked), (0, false), "the question passed by unseen");
    d.close();
    d.open();
    d.run(11 * SECOND);
    assert_eq!(d.card_name(), "Look for updates?");
    d.answer_card(false);
    d.run(26 * HOUR);
    d.close();
    d.open();
    d.run(HOUR);
    assert!(d.card().is_none(), "it is asked only once");
    assert_eq!(d.win.lookups.get(), 0);
});

scenario!(after_a_yes_it_looks_once_a_day, closed |d| {
    open(d, |_| {});
    d.win.release.replace(release("1.0.0"));
    d.run(11 * SECOND);
    d.answer_card(true);
    assert_eq!((d.win.lookups.get(), d.kept().updates.look), (1, true));
    d.run(23 * HOUR);
    assert_eq!(d.win.lookups.get(), 1);
    d.run(2 * HOUR);
    assert_eq!(d.win.lookups.get(), 2);
    assert!(d.card().is_none(), "an older version is no news");
    // Without a network it tries again sooner.
    d.win.release.take();
    d.run(24 * HOUR);
    assert_eq!(d.win.lookups.get(), 5, "after a day, and then every half an hour");
    d.open_settings();
    assert_eq!(page(d).0, "Couldn't reach GitHub. Please try again later");
});

scenario!(a_new_version_is_told_once_and_can_be_installed, closed |d| {
    open(d, looks);
    d.run(11 * SECOND);
    assert_eq!(d.card_name(), format!("CountLet {NEW} is available"));
    d.answer_card(false);
    d.run(50 * HOUR);
    assert!(d.card().is_none() && d.win.loads.get() == 0);
    d.open_settings();
    assert_eq!(page(d), (format!("Version {NEW} is available"), "Install".into(), true));
    // A timer is not lost for it.
    d.click((false, false));
    d.live(|l| l.invoke_press_update());
    d.run(MINUTE);
    assert_eq!((d.win.loads.get(), d.win.installs.borrow().len(), d.state()), (1, 0, State::Running));
    assert!(page(d).0.contains("as soon as no timer"));
    d.click((true, false));
    d.run(MINUTE);
    assert_eq!(*d.win.installs.borrow(), [NEW]);
    assert_eq!(d.kept().updates.installing.as_deref(), Some(NEW));
});

scenario!(the_card_installs_it_too, closed |d| {
    open(d, looks);
    d.run(11 * SECOND);
    d.answer_card(true);
    assert_eq!((d.win.installs.borrow().as_slice(), d.win.install_shown.get()), (&[NEW.to_string()][..], true), "the user waits for it");
});

scenario!(it_installs_by_itself_when_nothing_is_disturbed, closed |d| {
    open(d, installs);
    d.open_settings();
    d.run(5 * MINUTE);
    assert_eq!((d.win.loads.get(), d.win.installs.borrow().len()), (1, 0), "a window is open");
    d.close_settings();
    d.click((false, false));
    d.run(20 * MINUTE);
    assert!(d.win.installs.borrow().is_empty(), "a timer runs");
    d.run(7 * MINUTE);
    assert_eq!((d.win.installs.borrow().as_slice(), d.win.install_shown.get()), (&[NEW.to_string()][..], false), "nobody has asked for a window");
    assert!(d.card().is_none(), "without a word");
});

scenario!(the_result_of_a_stopwatch_is_not_lost, closed |d| {
    open(d, |s| {
        installs(s);
        s.mode = Mode::Stopwatch;
    });
    d.click((false, false));
    d.run(MINUTE);
    d.click((true, false));
    d.run(HOUR);
    assert!(d.win.installs.borrow().is_empty());
});

scenario!(the_next_countlet_says_how_it_went, closed |d| {
    let mine = env!("CARGO_PKG_VERSION");
    open(d, |s| {
        installs(s);
        s.updates.installing = Some(mine.into());
    });
    d.win.release.replace(release(mine));
    d.run(11 * SECOND);
    assert_eq!(d.card_name(), format!("CountLet is now version {mine}"));
    d.answer_card(true);
    assert_eq!(d.win.opened.take(), [format!("https://github.com/LaughingParrot/CountLet/releases/tag/v{mine}-plants")]);
    assert_eq!(d.kept().updates.installing, None);
});

scenario!(one_that_fails_is_not_tried_again_and_again, closed |d| {
    open(d, |s| {
        installs(s);
        s.updates.installing = Some(NEW.into());
    });
    d.run(11 * SECOND);
    assert_eq!(d.card_name(), format!("CountLet {NEW} couldn't be installed"));
    d.answer_card(false);
    d.run(50 * HOUR);
    assert_eq!(d.win.loads.get(), 0);
    // The next one is.
    d.win.release.replace(release("999.0.1"));
    d.run(25 * HOUR);
    assert_eq!(*d.win.installs.borrow(), ["999.0.1"]);
});

scenario!(windows_or_the_installer_refuses, closed |d| {
    open(d, installs);
    d.win.can_install.set(false);
    d.run(11 * SECOND);
    assert_eq!((d.win.installs.borrow().len(), d.kept().updates.skip.as_deref()), (1, Some(NEW)));
    d.close();
    // It starts, but CountLet is still here.
    d.prepare(installs);
    d.win.can_install.set(true);
    d.open();
    d.run(10 * MINUTE);
    d.open_settings();
    assert_eq!(page(d), (format!("Version {NEW} couldn't be installed"), "Open website".into(), true));
    // It could not be loaded, although the user wants it.
    d.close_settings();
    d.close();
    d.prepare(looks);
    d.win.can_load.set(false);
    d.open();
    d.run(11 * SECOND);
    d.answer_card(true);
    d.open_settings();
    assert_eq!(page(d).1, "Open website");
});

scenario!(a_copy_without_the_installer_only_leads_to_the_website, |d| {
    d.win.release.replace(release(NEW));
    d.run(MINUTE);
    assert!(d.card().is_none(), "nobody asks");
    d.open_settings();
    assert_eq!(page(d).1, "Check now");
    d.live(|l| l.invoke_press_update());
    assert_eq!((d.win.lookups.get(), page(d).1.as_str()), (1, "Open website"));
    assert!(!d.live(|l| l.get_update_installs()));
    d.live(|l| l.invoke_press_update());
    assert!(d.win.opened.borrow()[0].ends_with("/releases/tag/v999.0.0-plants") && d.win.loads.get() == 0);
});

scenario!(frozen_or_turned_off_it_stays_quiet, closed |d| {
    open(d, |s| {
        looks(s);
        s.frozen_until = Some(countlet_core::settings::Pause::Until(i64::MAX));
    });
    d.run(HOUR);
    assert_eq!(d.win.lookups.get(), 0);
    d.open_settings();
    d.live(|l| l.invoke_freeze(0));
    d.live(|l| l.invoke_set_update_look(false));
    d.run(30 * HOUR);
    assert_eq!(d.win.lookups.get(), 0);
    assert!(d.card().is_none());
});
