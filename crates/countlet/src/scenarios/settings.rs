//! The settings window: every control changes what it says, and nothing else.

use super::desk::{scenario, Desk, PAGES, SECOND};
use crate::{win::hub::News, Live, PageName};
use countlet_core::{
    clicks::{Click, ClickAction, ClickSetup, Column},
    engine::Mode,
    hotkey::Hotkey,
    settings::{Command, Ground, Settings, Shape, Theme, WhenFloating, WhenFull},
};
use slint::{ComponentHandle, Model};
use std::time::Duration;

/// Uses a control and gives what is in the file afterwards.
fn after(d: &Desk, f: impl FnOnce(&Live)) -> Settings {
    d.live(f);
    d.kept()
}

scenario!(each_switch_changes_its_own_setting_only, |d| {
    d.open_settings();
    d.live(|l| l.invoke_set_snap_title(false));
    d.live(|l| l.invoke_set_snap_title(true));
    let mut wanted = d.kept();
    type Step = (fn(&Live), fn(&mut Settings));
    let steps: [Step; 28] = [
        (|l| l.invoke_set_hide_in_captures(true), |s| s.privacy.hide_in_captures = true),
        (|l| l.invoke_set_hide_names(true), |s| s.privacy.hide_names = true),
        (|l| l.invoke_set_hide_names(false), |s| s.privacy.hide_names = false),
        (|l| l.invoke_set_ai_health(true), |s| s.usage.ai.health = true),
        (|l| l.invoke_choose_shape(1), |s| s.shape = Shape::Disc),
        (|l| l.invoke_choose_shape(1), |_| {}),
        (|l| l.invoke_choose_shape(0), |s| s.shape = Shape::Pill),
        (|l| l.invoke_choose_theme(2), |s| s.theme = Theme::Dark),
        (|l| l.invoke_choose_theme(1), |s| s.theme = Theme::Light),
        (|l| l.invoke_choose_theme(-7), |s| s.theme = Theme::System),
        (|l| l.invoke_choose_theme(i32::MAX), |s| s.theme = Theme::Dark),
        (|l| l.invoke_set_alert(30), |s| s.alert_secs = 30),
        (|l| l.invoke_set_alert(0), |s| s.alert_secs = 1),
        (|l| l.invoke_set_alert(1000), |s| s.alert_secs = 30),
        (|l| l.invoke_choose_time_up(1), |s| s.restarts = true),
        (|l| l.invoke_choose_time_up(0), |s| s.restarts = false),
        (|l| l.invoke_set_follow(false), |s| s.snap.follow = false),
        (|l| l.invoke_set_snap_taskbar(false), |s| s.snap.taskbar = false),
        (|l| l.invoke_set_move_away(false), |s| s.away.on = false),
        (|l| l.invoke_set_when_floating(1), |s| s.away.floating = WhenFloating::FadeAndMove),
        (|l| l.invoke_set_way_aside(0, false), |s| s.away.to_title_bar = false),
        (|l| l.invoke_set_way_aside(1, false), |s| s.away.to_side = false),
        (|l| l.invoke_set_way_aside(2, false), |s| s.away.to_corner = false),
        (|l| l.invoke_set_when_full(1), |s| (s.away.full, s.away.asked) = (WhenFull::Notify, true)),
        (|l| l.invoke_set_when_full(2), |s| s.away.full = WhenFull::Normal),
        (|l| l.invoke_set_when_full(1), |s| s.away.full = WhenFull::Notify),
        (|l| l.invoke_set_update_look(true), |s| (s.updates.look, s.updates.asked) = (true, true)),
        (|l| l.invoke_set_notify_failures(false), |s| s.diagnostics.notify = false),
    ];
    for (i, (use_it, change)) in steps.into_iter().enumerate() {
        change(&mut wanted);
        let mut is = after(d, use_it);
        // The widget may lie elsewhere when its size changes.
        (is.position, is.fixed_edge) = (wanted.position, wanted.fixed_edge);
        assert_eq!(is, wanted, "step {i}");
    }
    let shown = d.live(|l| (l.get_theme(), l.get_alert_secs(), l.get_follow(), l.get_when_full(), l.get_notify_failures()));
    assert_eq!(shown, (2, 30, false, 1, false));
});

scenario!(countlet_can_be_missing_in_screenshots, |d| {
    assert!(!d.win.hidden.get());
    d.open_settings();
    d.live(|l| l.invoke_set_hide_in_captures(true));
    assert!(d.win.hidden.get() && d.live(|l| l.get_hide_in_captures()));
    d.close();
    d.win.hidden.set(false);
    d.open();
    assert!(d.win.hidden.get(), "from the start on");
});

scenario!(what_was_chosen_is_still_there_the_next_time, |d| {
    d.open_settings();
    d.live(|l| l.invoke_choose_theme(2));
    d.live(|l| l.invoke_type_duration(1, 2, 3));
    // Closed before the usual moment of saving.
    d.close();
    d.open();
    assert_eq!((d.secs(), d.app().stage.is_dark()), (3723, true));
});

scenario!(the_ground_of_ticklet_is_chosen_by_the_user, closed |d| {
    d.prepare(|s| s.theme = Theme::Light);
    d.open();
    d.open_settings();
    let ground = |d: &Desk| {
        let c = d.app().stage.body.ui.get_ground();
        [c.red(), c.green(), c.blue()]
    };
    assert_eq!((ground(d), d.live(|l| l.get_ground())), (Ground::NEAR_WHITE, 0));
    // Each of them goes with the theme.
    for (i, (_, dark, light)) in Ground::OFFERED.into_iter().enumerate() {
        d.live(|l| l.invoke_choose_ground(i as i32));
        assert_eq!((ground(d), d.live(|l| l.get_ground())), (light, i as i32));
        d.live(|l| l.invoke_choose_theme(2));
        assert_eq!(ground(d), dark);
        d.live(|l| l.invoke_choose_theme(1));
    }
    // The user's own. Nothing changes until it is mixed.
    let own = Ground::OFFERED.len() as i32;
    let before = d.kept().ground;
    d.live(|l| l.invoke_choose_ground(own));
    assert!(d.live(|l| l.get_mixing()));
    d.draw();
    assert_eq!(d.kept().ground, before);
    let [dark, light] = [[40, 20, 90], [200, 220, 90]].map(|[r, g, b]: [u8; 3]| slint::Color::from_rgb_u8(r, g, b));
    d.live(|l| l.invoke_set_own_ground(dark, light));
    assert_eq!((ground(d), d.live(|l| l.get_ground())), ([200, 220, 90], own));
    d.live(|l| {
        let row = l.get_grounds().iter().last().unwrap();
        assert_eq!((row.dark, row.light, l.get_ground_body()), (dark, light, light), "the pictures in the settings show it too");
    });
    d.close();
    d.open();
    assert_eq!(ground(d), [200, 220, 90]);
    d.open_settings();
    d.live(|l| l.invoke_choose_theme(2));
    assert_eq!(ground(d), [40, 20, 90]);
});

scenario!(windows_ends_and_everything_is_saved_at_once, |d| {
    d.open_settings();
    d.live(|l| l.invoke_set_alert(17));
    d.app().news(News::Ending);
    d.vanish();
    assert_eq!(Settings::peek(&d.settings_file()).alert_secs, 17);
    d.open();
    assert!(!d.knows_of_crash());
});

scenario!(one_window_at_a_time_and_none_left_behind, |d| {
    for _ in 0..3 {
        d.open_settings();
        let app = d.app();
        app.dialogs.open_settings();
        assert!(app.views.settings.borrow().is_some());
        d.run(SECOND);
        d.close_settings();
        assert!(app.views.settings.borrow().is_none());
    }
});

scenario!(every_page_can_be_drawn_in_both_themes, |d| {
    d.open_settings();
    for theme in [1, 2] {
        d.live(|l| l.invoke_choose_theme(theme));
        for page in PAGES {
            d.app().views.open_page(page);
            assert_eq!(d.page(), page);
            d.draw();
        }
    }
});

scenario!(quit_asks_nobody, |d| {
    d.open_settings();
    assert!(!d.has_quit());
    d.live(|l| l.invoke_quit());
    assert!(d.has_quit());
});

scenario!(opening_countlet_again_shows_the_one_that_runs, |d| {
    d.news(News::OpenedAgain);
    assert_eq!(d.page(), PageName::General, "from the Start menu the settings open");
    d.app().views.open_page(PageName::Alerts);
    d.settle();
    d.news(News::OpenedAgain);
    assert_eq!(d.page(), PageName::Alerts, "an open window only comes to the front");
});

scenario!(launch_at_startup_goes_on_and_off, |d| {
    d.open_settings();
    assert!(!d.live(|l| l.get_startup()));
    for on in [true, true, false, false] {
        d.live(|l| l.invoke_set_startup(on));
        assert_eq!((d.live(|l| l.get_startup()), crate::win::startup::is_on()), (on, on));
    }
});

// ---- Shortcuts ----

fn press(d: &Desk, k: Hotkey) {
    d.news(News::Key(k));
}

fn row(d: &Desk, c: Command) -> (Vec<String>, String) {
    let row = d.live(|l| l.get_shortcuts().row_data(c as usize)).unwrap();
    (row.keys.iter().map(|k| k.to_string()).collect(), row.warning.to_string())
}

scenario!(recording_a_shortcut, |d| {
    let plain = |key: u16| Hotkey { ctrl: false, alt: false, shift: false, win: false, key };
    d.open_settings();
    assert_eq!(row(d, Command::Restart).0, ["Alt", "2"]);
    d.live(|l| l.invoke_record(Command::Restart as i32));
    assert_eq!(d.live(|l| l.get_recording()), Command::Restart as i32);
    press(d, plain(0x11));
    assert_eq!(d.live(|l| l.get_recording()), Command::Restart as i32, "only Ctrl so far");
    press(d, Hotkey::ctrl_alt(b'R'.into()));
    assert_eq!((d.live(|l| l.get_recording()), row(d, Command::Restart)), (-1, (vec!["Ctrl".into(), "Alt".into(), "R".into()], String::new())));
    d.live(|l| l.invoke_record(Command::Restart as i32));
    press(d, plain(b'R'.into()));
    assert_eq!(row(d, Command::Restart), (vec!["Ctrl".into(), "Alt".into(), "R".into()], "Add Ctrl, Alt or Win".into()));
    d.live(|l| l.invoke_record(Command::Restart as i32));
    press(d, plain(0x1B));
    assert_eq!(row(d, Command::Restart).1, "", "Esc leaves everything as it was");
    d.live(|l| l.invoke_record(Command::Restart as i32));
    d.news(News::KeysLost);
    assert_eq!(d.live(|l| l.get_recording()), -1);
    press(d, Hotkey::ctrl_alt(b'X'.into()));
    d.live(|l| l.invoke_record(Command::Stop as i32));
    press(d, plain(0x08));
    let s = d.kept();
    assert_eq!((s.shortcuts[&Command::Restart], s.shortcuts[&Command::Stop]), (Some(Hotkey::ctrl_alt(b'R'.into())), None));
    d.live(|l| l.invoke_record(77));
    assert_eq!(d.live(|l| l.get_recording()), -1);
});

scenario!(a_shortcut_that_another_app_has, closed |d| {
    d.win.keys_taken.set(true);
    d.open();
    d.open_settings();
    assert_eq!(row(d, Command::Stop).1, "In use by another app");
    assert!(d.log().contains("SHORTCUT-TAKEN"));
    d.live(|l| l.invoke_record(Command::Follow as i32));
    press(d, Hotkey::ctrl_alt(b'F'.into()));
    assert_eq!(row(d, Command::Follow).1, "In use by another app. Not saved");
    assert_eq!(d.kept().shortcuts[&Command::Follow], Command::Follow.default_key());
    // The other app has closed. Recording asks again for all of them.
    d.win.keys_taken.set(false);
    d.live(|l| l.invoke_record(Command::Follow as i32));
    press(d, Hotkey::ctrl_alt(b'F'.into()));
    assert_eq!((row(d, Command::Follow).1, d.kept().shortcuts[&Command::Follow]), (String::new(), Some(Hotkey::ctrl_alt(b'F'.into()))));
});

/// Records this shortcut for an action.
fn give(d: &Desk, c: Command, k: Hotkey) {
    d.live(|l| l.invoke_record(c as i32));
    press(d, k);
}

/// Start / Pause gets the shortcut of Stop, which cannot be saved.
fn clash(d: &Desk) {
    d.open_settings();
    d.live(|l| l.invoke_open_page(PageName::Shortcuts));
    give(d, Command::StartPause, Command::Stop.default_key().unwrap());
    let both = [row(d, Command::StartPause), row(d, Command::Stop)];
    assert_eq!(both, [(vec!["Alt".into(), "3".into()], "Same as Stop. Not saved".into()), (vec!["Alt".into(), "3".into()], "Same as Start / Pause".into())]);
    assert_eq!(d.kept().shortcuts, Settings::default().shortcuts);
    assert!(d.live(|l| l.get_shortcuts_unsaved()));
}

scenario!(a_clash_is_shown_and_ends_when_either_is_changed, |d| {
    clash(d);
    give(d, Command::Stop, Command::StartPause.default_key().unwrap());
    assert_eq!((row(d, Command::StartPause).1, row(d, Command::Stop).1), (String::new(), String::new()));
    let kept = d.kept().shortcuts;
    assert_eq!((kept[&Command::StartPause], kept[&Command::Stop]), (Command::Stop.default_key(), Command::StartPause.default_key()));
    assert!(!d.live(|l| l.get_shortcuts_unsaved()));
    // One reset clashes again. Resetting all ends that.
    d.live(|l| l.invoke_reset_shortcut(Command::Stop as i32));
    assert_eq!(row(d, Command::Stop).1, "Same as Start / Pause. Not saved");
    d.live(|l| l.invoke_reset_shortcut(-1));
    assert_eq!(d.kept().shortcuts, Settings::default().shortcuts);
    let changed = |c: Command| d.live(|l| l.get_shortcuts().row_data(c as usize)).unwrap().is_changed;
    assert!(!Command::ALL.into_iter().any(changed) && !d.live(|l| l.get_shortcuts_unsaved()));
    d.live(|l| l.invoke_reset_shortcut(77));
    give(d, Command::Follow, Hotkey::ctrl_alt(b'F'.into()));
    assert!(changed(Command::Follow) && !changed(Command::Stop));
    d.live(|l| l.invoke_reset_shortcut(Command::Follow as i32));
    assert_eq!(d.kept().shortcuts, Settings::default().shortcuts);
});

scenario!(leaving_the_page_with_a_clash_asks_first, |d| {
    clash(d);
    for (answer, there, asked) in [(0, PageName::Shortcuts, true), (1, PageName::General, false)] {
        d.live(|l| l.invoke_open_page(PageName::General));
        d.settle();
        assert_eq!(d.page(), PageName::Shortcuts, "it stays until the user has decided");
        assert_eq!(d.question(), "Some shortcuts aren't saved");
        d.live(|l| l.invoke_answer_question(answer));
        d.settle();
        assert_eq!((d.page(), d.live(|l| l.get_shortcuts_unsaved())), (there, asked));
        assert_eq!(d.question(), "");
    }
    assert_eq!(row(d, Command::StartPause), (vec!["Alt".into(), "1".into()], String::new()));
    assert_eq!(d.kept().shortcuts, Settings::default().shortcuts);
});

scenario!(closing_settings_with_a_clash_asks_first, |d| {
    clash(d);
    let dismiss = || {
        let s = d.app().views.settings.borrow().as_ref().map(ComponentHandle::clone_strong);
        s.unwrap().invoke_dismiss();
        d.settle();
    };
    let is_open = || d.app().views.settings.borrow().is_some();
    dismiss();
    assert!(is_open());
    d.live(|l| l.invoke_answer_question(0));
    assert!(is_open() && d.live(|l| l.get_shortcuts_unsaved()));
    dismiss();
    let s = d.app().views.settings.borrow().as_ref().map(ComponentHandle::clone_strong).unwrap();
    s.global::<Live>().invoke_answer_question(1);
    d.settle();
    assert!(!is_open());
    assert_eq!(d.kept().shortcuts, Settings::default().shortcuts);
});

// ---- Clicks ----

/// Where an action is in the list of the state Ready.
fn place(a: ClickAction) -> i32 {
    Column::Ready.actions().iter().position(|b| *b == a).unwrap() as i32
}

fn cell(s: &ClickSetup, m: Mode) -> ClickAction {
    s.table(m).cell(Click::Shift, Column::Ready)
}

scenario!(clicks_can_be_changed_taken_back_and_reset, |d| {
    d.open_settings();
    let to_shape = |l: &Live| l.invoke_choose_click(Click::Shift as i32, Column::Ready as i32, place(ClickAction::SwitchShape));
    assert_eq!(cell(&after(d, to_shape).clicks, Mode::Timer), ClickAction::SwitchShape);
    d.click((false, true));
    assert_eq!(d.kept().shape, Shape::Disc);
    d.live(|l| l.invoke_reset_row(Click::Shift as i32));
    assert_eq!((cell(&d.kept().clicks, Mode::Timer), d.live(|l| l.get_undo_text())), (ClickAction::NoAction, "Actions reset".into()));
    d.live(|l| l.invoke_undo());
    assert_eq!((cell(&d.kept().clicks, Mode::Timer), d.live(|l| l.get_undo_text())), (ClickAction::SwitchShape, "".into()));
    d.live(|l| l.invoke_reset_clicks(0));
    d.run(6 * SECOND);
    assert_eq!(d.live(|l| l.get_undo_text()), "", "the offer ends");
    d.live(|l| l.invoke_undo());
    assert_eq!(d.kept().clicks, ClickSetup::default());
    // Places that no table has.
    for (r, c, a) in [(-1, 0, 0), (4, 0, 0), (0, 3, 0), (0, 0, 7), (0, 2, 5), (i32::MIN, i32::MAX, -1)] {
        d.live(|l| l.invoke_choose_click(r, c, a));
    }
    d.live(|l| l.invoke_reset_row(4));
    assert_eq!(d.kept().clicks, ClickSetup::default());
});

scenario!(a_click_opens_the_quick_panel_or_the_settings, |d| {
    let open = || (d.app().views.panel.borrow().is_some(), d.app().views.settings.borrow().is_some());
    d.click((true, true));
    assert_eq!(open(), (true, false), "as it always did");
    let choose = |a| d.app().saved.settings().borrow_mut().clicks.all.set(Click::CtrlShift, Column::Ready, a);
    choose(ClickAction::Settings);
    d.click((true, true));
    assert_eq!(open(), (false, true));
});

scenario!(clicks_for_each_mode_and_back_to_one_setup, |d| {
    d.open_settings();
    let choose = |a: ClickAction| move |l: &Live| l.invoke_choose_click(Click::Shift as i32, Column::Ready as i32, place(a));
    d.live(|l| l.invoke_choose_per_mode(true));
    d.live(choose(ClickAction::Start));
    d.live(|l| l.invoke_choose_tab(1));
    let s = after(d, choose(ClickAction::Settings)).clicks;
    assert_eq!((s.per_mode, cell(&s, Mode::Timer), cell(&s, Mode::Stopwatch)), (true, ClickAction::Start, ClickAction::Settings));
    d.live(|l| l.invoke_choose_per_mode(false));
    assert!(d.live(|l| l.get_ask_keep()) && d.kept().clicks.per_mode, "one of them would be lost");
    d.live(|l| l.invoke_answer_keep(0));
    assert!(!d.live(|l| l.get_ask_keep()) && d.kept().clicks.per_mode);
    d.live(|l| l.invoke_reset_clicks(1));
    assert_eq!(d.live(|l| l.get_undo_text()), "Both profiles reset");
    d.live(|l| l.invoke_undo());
    d.live(|l| l.invoke_choose_per_mode(false));
    d.live(|l| l.invoke_answer_keep(2));
    let s = d.kept().clicks;
    assert_eq!((s.per_mode, cell(&s, Mode::Timer)), (false, ClickAction::Settings));
    // Two equal setups need no question.
    d.live(|l| l.invoke_choose_per_mode(true));
    d.live(|l| l.invoke_choose_per_mode(false));
    assert!(!d.live(|l| l.get_ask_keep()) && !d.kept().clicks.per_mode);
});

scenario!(quick_changes_are_written_once_and_the_last_one_counts, |d| {
    d.open_settings();
    d.live(|l| l.invoke_set_alert(9));
    d.kept();
    let before = std::fs::metadata(d.settings_file()).unwrap().modified().unwrap();
    for n in 1..=30 {
        d.live(|l| l.invoke_set_alert(n));
        d.run(Duration::from_millis(20));
    }
    assert_eq!(std::fs::metadata(d.settings_file()).unwrap().modified().unwrap(), before, "not yet");
    assert_eq!(d.kept().alert_secs, 30);
});

scenario!(every_page_scrolls_to_its_end, |d| {
    d.open_settings();
    for page in [
        PageName::General, PageName::Ticklet, PageName::Position, PageName::Alerts, PageName::Tracking, PageName::Report, PageName::Ai,
        PageName::Reminders, PageName::Focus, PageName::Sleep, PageName::Help,
    ] {
        d.app().views.settings.borrow().as_ref().unwrap().set_page(page);
        d.run(SECOND);
        let views = d.app();
        let views = views.views.settings.borrow();
        let s = views.as_ref().unwrap();
        assert!(s.get_page_scrolls() >= s.get_page_needs(), "{page:?} needs {} and gets {}", s.get_page_needs(), s.get_page_scrolls());
    }
});

scenario!(the_settings_window_keeps_the_size_it_was_given, |d| {
    let size = |w: u32, h: u32| {
        d.app().views.settings.borrow().as_ref().unwrap().window().set_size(slint::PhysicalSize::new(w, h));
        d.app().dialogs.settings_sized();
        d.run(SECOND);
    };
    let opened = || {
        let views = d.app();
        let views = views.views.settings.borrow();
        let s = views.as_ref().unwrap();
        (s.get_opened_width(), s.get_opened_height())
    };
    d.open_settings();
    assert_eq!(opened(), (860.0, 690.0));
    size(860, 690);
    assert_eq!(d.kept().window, None, "it only opened");
    size(1200, 800);
    assert_eq!(d.kept().window, Some((1200, 800)));
    d.close_settings();
    d.open_settings();
    assert_eq!(opened(), (1200.0, 800.0));
    // Smaller, and back again.
    size(900, 700);
    size(1200, 800);
    assert_eq!(d.kept().window, Some((1200, 800)));
    size(0, 0);
    assert_eq!(d.kept().window, Some((1200, 800)), "minimised");
    d.close_settings();
    // The next screen is a small one, and the wish stays.
    d.win.screens.borrow_mut()[0].work.h = 600;
    d.open_settings();
    assert!(opened().1 < 600.0);
    size(1200, opened().1 as u32);
    assert_eq!(d.kept().window, Some((1200, 800)));
});

scenario!(the_ring_can_be_drawn_in_many_ways, |d| {
    use countlet_core::settings::{Design, Ring, Stages};
    use slint::{Color, Model};
    d.open_settings();
    assert_eq!(d.live(|l| l.get_ring_designs()).row_count(), Design::ALL.len());
    let ring = |d: &Desk| d.kept().ring;
    for (i, design) in Design::ALL.into_iter().enumerate() {
        d.live(|l| l.invoke_choose_ring_design(i as i32));
        assert_eq!((ring(d).design, d.live(|l| l.get_ring_design())), (design, i as i32));
        d.draw();
    }
    d.live(|l| l.invoke_choose_ring_set(2));
    assert_eq!(ring(d).stages, Some(Stages::OFFERED[1].1));
    assert!(d.app().stage.body.ui.get_inks().staged && d.live(|l| l.get_ring_inks()).staged, "it is there at once");
    d.live(|l| l.invoke_set_ring_end(0, 70));
    d.live(|l| l.invoke_set_ring_colour(3, Color::from_rgb_u8(1, 2, 3)));
    let own = ring(d).stages.unwrap();
    assert_eq!((own.until, own.colours[3]), ([70, 25, 10], [1, 2, 3]));
    assert_eq!(d.live(|l| (l.get_ring_sets().row_count(), l.get_ring_set())), (6, 5), "it is the user's own now");
    for (stage, percent) in [(-1, 5), (3, 5), (9, 9)] {
        d.live(|l| l.invoke_set_ring_end(stage, percent));
        d.live(|l| l.invoke_choose_ring_design(-1));
    }
    d.live(|l| l.invoke_set_ring_colour(4, Color::from_rgb_u8(9, 9, 9)));
    d.live(|l| l.invoke_choose_ring_set(5));
    d.live(|l| l.invoke_choose_ring_set(99));
    assert_eq!(ring(d).stages, Some(own), "nothing of that is there");
    d.live(|l| l.invoke_choose_ring_set(0));
    assert_eq!(ring(d).stages, None);
    d.live(|l| l.invoke_reset_ring());
    assert_eq!(ring(d), Ring::default());
});
