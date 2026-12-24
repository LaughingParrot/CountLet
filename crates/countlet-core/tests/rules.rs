//! Checks whole rules from the design over every combination, not single examples.

use countlet_core::{
    clicks::{hover_icon, Click, ClickAction, ClickTable, Column, HoverIcon},
    engine::{Action, Engine, Event, Mode, Refused, State},
    format::time_text,
    geometry::{anchor_for, fit, is_on_button, keep_visible, message_spot, nearest, panel_spot, Rect},
    hotkey::Hotkey,
    settings::{Settings, Shape, Theme},
};
use std::{collections::BTreeSet, fs, path::PathBuf, time::Duration};

const ACTIONS: [Action; 5] = [Action::Start, Action::Resume, Action::Pause, Action::Restart, Action::Stop];
const STATES: [State; 4] = [State::Ready, State::Running, State::Paused, State::TimeUp];

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// A 10 second timer or a stopwatch, brought into a state. The time is then 100 s.
fn engine_in(mode: Mode, state: State) -> Engine {
    let mut e = Engine::new(mode, ms(10_000), ms(2_000));
    match state {
        State::Ready => {}
        State::Running => drop(e.apply(Action::Start, ms(97_000))),
        State::Paused => {
            e.apply(Action::Start, ms(90_000)).unwrap();
            e.apply(Action::Pause, ms(93_000)).unwrap();
        }
        State::TimeUp => {
            e.apply(Action::Start, ms(89_500)).unwrap();
            assert_eq!(e.tick(ms(99_500)), Some(Event::TimeUp));
        }
    }
    assert_eq!(e.view(ms(100_000)).state, state);
    e
}

/// A small repeatable source of variety.
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % n
    }
}

#[test]
fn every_action_in_every_state() {
    use Refused::*;
    use State::*;
    for mode in [Mode::Timer, Mode::Stopwatch] {
        for state in STATES {
            if mode == Mode::Stopwatch && state == TimeUp {
                continue;
            }
            for a in ACTIONS {
                let want = match (state, a) {
                    (_, Action::Restart) | (Ready | TimeUp | Paused, Action::Start) | (Paused, Action::Resume) => {
                        Ok(Running)
                    }
                    (Running, Action::Start | Action::Resume) => Err(AlreadyRunning),
                    (Running, Action::Pause) => Ok(Paused),
                    (Running | Paused | TimeUp, Action::Stop) => Ok(Ready),
                    (Ready, Action::Stop) => Err(AlreadyStopped),
                    (Ready | Paused | TimeUp, Action::Pause) => Err(NothingToPause),
                    (Ready | TimeUp, Action::Resume) => Err(NothingToResume),
                };
                let mut e = engine_in(mode, state);
                let before = e.view(ms(100_000));
                let got = e.apply(a, ms(100_000)).map(|_| e.view(ms(100_000)).state);
                assert_eq!(got, want, "{mode:?} {state:?} {a:?}");
                if want.is_err() {
                    assert_eq!(e.view(ms(100_000)), before, "a refused action changes nothing");
                }
            }
        }
    }
}

/// Compares the engine with a plain model that adds up the time step by step.
#[test]
fn random_use_never_breaks_the_rules() {
    for seed in 1..=60 {
        let mut dice = Dice(seed);
        let (mut mode, mut duration, mut alert) = (Mode::Timer, 5_000, 2_000);
        // The stopwatch: its interval, the intervals announced, and how long the present alert has lasted.
        let (mut every, mut reached, mut glow) = (60_000, 0, None::<u64>);
        let mut e = Engine::new(mode, ms(duration), ms(alert));
        let (mut state, mut run, mut used, mut up, mut last) = (State::Ready, duration, 0u64, 0u64, None);
        let mut now = 1_000_000;
        for step in 0..1_500 {
            let passed = [0, 1, 40, 999, 1_000, 1_001, 2_500, 7_200_000][dice.below(8) as usize];
            now += passed;
            let mut event = None;
            match state {
                State::Running => {
                    used += passed;
                    if mode == Mode::Timer && used >= run {
                        (state, up, event) = (State::TimeUp, 0, Some(Event::TimeUp));
                    }
                    if mode == Mode::Stopwatch {
                        glow = glow.map(|g| g + passed);
                        if used / every > reached {
                            (reached, glow, event) = (used / every, Some(0), Some(Event::Interval));
                        } else if glow.is_some_and(|g| g >= alert.min(every)) {
                            (glow, event) = (None, Some(Event::AlertOver));
                        }
                    }
                }
                State::TimeUp => {
                    up += passed;
                    if up >= alert {
                        (state, event) = (State::Ready, Some(Event::AlertOver));
                    }
                }
                _ => {}
            }
            assert_eq!(e.tick(ms(now)), event, "seed {seed} step {step}");

            match dice.below(10) {
                0 => {
                    duration = 1_000 * (1 + dice.below(9));
                    e.set_duration(ms(duration));
                }
                1 => {
                    let m = if dice.below(2) == 0 { Mode::Timer } else { Mode::Stopwatch };
                    if m != mode {
                        (mode, state, last, glow) = (m, State::Ready, None, None);
                    }
                    e.set_mode(m);
                }
                2 => {
                    alert = 1_000 * (1 + dice.below(5));
                    e.set_alert(ms(alert));
                }
                9 => {
                    every = [1_000, 3_000, 60_000, 7_000_000][dice.below(4) as usize];
                    e.set_every(ms(every), ms(now));
                    if state != State::Ready && mode == Mode::Stopwatch {
                        reached = used / every;
                    }
                    // A shorter interval may also cut the present alert short: noticed at the next tick.
                }
                n => {
                    let a = ACTIONS[(n - 3) as usize % 5];
                    let ok = e.apply(a, ms(now)).is_ok();
                    let begins = a == Action::Restart || (a == Action::Start && state != State::Running);
                    let expected = match (a, state) {
                        (Action::Start | Action::Resume, State::Paused) => {
                            state = State::Running;
                            true
                        }
                        _ if begins => {
                            (state, run, used, last, reached) = (State::Running, duration, 0, None, 0);
                            true
                        }
                        (Action::Pause, State::Running) => {
                            state = State::Paused;
                            true
                        }
                        (Action::Stop, State::Running | State::Paused | State::TimeUp) => {
                            last = (mode == Mode::Stopwatch).then_some(used / 1_000);
                            state = State::Ready;
                            true
                        }
                        _ => false,
                    };
                    assert_eq!(ok, expected, "seed {seed} step {step} {a:?}");
                    if ok {
                        glow = None;
                    }
                }
            }

            let v = e.view(ms(now));
            assert_eq!(v.state, state, "seed {seed} step {step}");
            assert_eq!(v.alerting, glow.is_some(), "seed {seed} step {step}");
            assert!((0.0..=1.0).contains(&v.fraction), "{}", v.fraction);
            let secs = match (mode, state) {
                (Mode::Timer, State::Ready) => duration / 1_000,
                (Mode::Timer, State::TimeUp) => 0,
                (Mode::Timer, _) => (run - used).div_ceil(1_000),
                (Mode::Stopwatch, State::Ready) => last.unwrap_or(0),
                (Mode::Stopwatch, _) => used / 1_000,
            };
            assert_eq!(v.secs, secs, "seed {seed} step {step} {mode:?} {state:?}");
            assert_eq!(v.final_time, if state == State::Ready { last } else { None });
            assert!(
                mode == Mode::Stopwatch || state == State::TimeUp || v.secs > 0,
                "zero is shown only when time is up"
            );
            // Nothing may tick when idle, and a running clock must always have a next step.
            let next = e.next_change(ms(now));
            assert_eq!(next.is_some(), matches!(state, State::Running | State::TimeUp));
        }
    }
}

/// Sleeping exactly until the next change shows every second once and never spins.
#[test]
fn shows_each_second_exactly_once() {
    for (mode, start) in [(Mode::Timer, 0), (Mode::Timer, 377), (Mode::Stopwatch, 0), (Mode::Stopwatch, 811)] {
        let mut e = Engine::new(mode, ms(90_000), ms(2_000));
        // An alert is over at a full second, so it adds no extra step.
        e.set_every(ms(100_000), ms(0));
        let mut now = 5_000 + start;
        e.apply(Action::Start, ms(now)).unwrap();
        let mut shown = vec![e.view(ms(now)).secs];
        for _ in 0..90 {
            // The app wakes 1 ms late on purpose.
            now += e.next_change(ms(now)).unwrap().as_millis() as u64 + 1;
            e.tick(ms(now));
            shown.push(e.view(ms(now)).secs);
        }
        let want: Vec<u64> = if mode == Mode::Timer { (0..=90).rev().collect() } else { (0..=90).collect() };
        assert_eq!(shown, want);
    }
}

#[test]
fn default_clicks_do_what_the_design_says() {
    use State::*;
    let t = ClickTable::default();
    let after = |c: Click, s: State| {
        let mut e = engine_in(Mode::Timer, s);
        let a = match t.get(c, s) {
            ClickAction::Start => Action::Start,
            ClickAction::Resume => Action::Resume,
            ClickAction::Pause => Action::Pause,
            ClickAction::Restart => Action::Restart,
            ClickAction::Stop => Action::Stop,
            _ => return None,
        };
        e.apply(a, ms(100_000)).expect("a default click is never refused");
        Some(e.view(ms(100_000)).state)
    };
    for (click, want) in [
        (Click::Plain, [Some(Running), Some(Paused), Some(Running), Some(Running)]),
        (Click::Shift, [None, Some(Running), Some(Running), Some(Ready)]),
        (Click::Ctrl, [None, Some(Ready), Some(Ready), Some(Ready)]),
        (Click::CtrlShift, [None; 4]),
    ] {
        assert_eq!(STATES.map(|s| after(click, s)), want, "{click:?}");
    }
}

/// "Only what makes sense can be chosen", so no choice is ever refused, and only "No action" is grey.
#[test]
fn no_action_that_can_be_chosen_is_refused() {
    for state in STATES {
        for a in Column::from(state).actions() {
            let action = match a {
                ClickAction::Start => Action::Start,
                ClickAction::Resume => Action::Resume,
                ClickAction::Pause => Action::Pause,
                ClickAction::Restart => Action::Restart,
                ClickAction::Stop => Action::Stop,
                _ => continue,
            };
            for mode in [Mode::Timer, Mode::Stopwatch] {
                if mode == Mode::Timer || state != State::TimeUp {
                    assert!(engine_in(mode, state).apply(action, ms(100_000)).is_ok(), "{a:?} while {state:?}");
                }
            }
        }
        for click in Click::ALL {
            for a in Column::from(state).actions() {
                let grey = matches!(hover_icon(*a, click, state), HoverIcon::GreyDot | HoverIcon::GreyStop);
                assert_eq!(grey, *a == ClickAction::NoAction, "{a:?} while {state:?}");
            }
        }
    }
}

#[test]
fn every_possible_time_fits_the_pill() {
    for secs in (0..=360_000).step_by(7).chain([359_999, 360_000]) {
        let t = time_text(secs);
        assert!(t.digits.len() <= 9, "{secs}");
        let back = t.digits.split(':').fold(0, |n, part| n * 60 + part.parse::<u64>().unwrap());
        assert_eq!(back, secs);
        assert_eq!(t.unit == "sec", secs < 60);
    }
}

#[test]
fn every_key_code_is_safe() {
    let mut names = BTreeSet::new();
    for key in 0..=u16::from(u8::MAX) {
        for held in 0..16u8 {
            let k = Hotkey { ctrl: held & 1 > 0, alt: held & 2 > 0, shift: held & 4 > 0, win: held & 8 > 0, key };
            assert!(k.labels().iter().all(|l| !l.is_empty()));
            assert!(!k.is_allowed() || k.ctrl || k.alt || k.win, "a key without these would block typing");
            if k.is_allowed() && held == 1 {
                assert!(names.insert(k.labels().join("+")), "two keys share the name {:?}", k.labels());
            }
        }
    }
    assert!(names.len() > 80);
}

#[test]
fn default_shortcuts_keep_away_from_typing_and_the_number_pad() {
    let s = Settings::default();
    let keys: Vec<Hotkey> = s.shortcuts.values().copied().flatten().collect();
    assert!(!keys.is_empty());
    for k in &keys {
        // Ctrl+Alt is AltGr, which types signs. Alt with a letter opens menus. The Windows key belongs to Windows.
        assert!(k.alt && !k.win && (!k.ctrl || k.shift), "{k:?}");
        assert!(k.ctrl || !matches!(k.key, 0x30..=0x39 | 0x41..=0x5A), "{k:?}");
        // Number pad keys, and the block they share codes with: Page Up to Down, Insert, Delete.
        assert!(!matches!(k.key, 0x21..=0x28 | 0x2D | 0x2E | 0x60..=0x6F), "{k:?}");
    }
    assert_eq!(keys.iter().map(Hotkey::labels).collect::<BTreeSet<_>>().len(), keys.len());
}

const LAPTOP: Rect = Rect::new(0, 0, 1920, 1020);
const RIGHT: Rect = Rect::new(1920, -300, 2560, 1392);
const LEFT: Rect = Rect::new(-1280, 200, 1280, 984);

fn inside(r: Rect, a: Rect) -> bool {
    r.x >= a.x && r.y >= a.y && r.x + r.w <= a.x + a.w && r.y + r.h <= a.y + a.h
}

#[test]
fn always_fully_on_one_screen() {
    let screens = [LAPTOP, RIGHT, LEFT];
    for x in (-2_500..5_500).step_by(53) {
        for y in (-900..2_300).step_by(47) {
            for (w, h) in [(55, 55), (152, 55), (188, 44)] {
                let r = keep_visible(Rect::new(x, y, w, h), &screens);
                assert_eq!(screens.iter().filter(|a| inside(r, **a)).count(), 1, "{x},{y} {w}x{h} -> {r:?}");
                assert_eq!(keep_visible(r, &screens), r, "a good place is left alone");

                // Every change of width, from any resting place.
                let home = nearest(r, &screens).unwrap();
                for size in [(55, 55), (230, 55)] {
                    let grown = fit(r, size, anchor_for(r, home), &screens);
                    assert!(inside(grown, home), "{r:?} -> {grown:?}");
                }

                let message = message_spot(r, (170, 40), home, 5);
                assert!(inside(message, home), "{message:?}");
                assert!(message.y >= r.y + r.h || message.y + message.h <= r.y, "the message covers the widget");
            }
        }
    }
    for area in screens {
        assert!(inside(panel_spot((480, 458), area, 15), area));
    }
}

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("countlet-rules-{}-{name}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir.join("settings.json")
}

#[test]
fn a_cut_off_settings_file_never_crashes() {
    let path = folder("cut");
    let whole = {
        let s = Settings { shape: Shape::Disc, theme: Theme::Light, duration_secs: 77, ..Default::default() };
        s.save(&path).unwrap();
        fs::read(&path).unwrap()
    };
    let last = whole.len() - 1;
    for end in 0..last {
        assert_eq!(Settings::parse(&whole[..end]), None, "cut at {end}");
    }
    for end in [0, 1, last / 2, last] {
        fs::write(&path, &whole[..end]).unwrap();
        assert_eq!(Settings::load(&path), (Settings::default(), false), "cut at {end}");
        assert!(!path.exists(), "the damaged file is set aside");
    }
    fs::write(&path, &whole).unwrap();
    assert_eq!(Settings::load(&path).0.duration_secs, 77);
}

#[test]
fn wrong_or_unknown_settings() {
    let path = folder("wrong");
    for text in [
        "",
        "null",
        "7",
        r#"{"mode":"Clock"}"#,
        r#"{"duration_secs":-5}"#,
        r#"{"duration_secs":"long"}"#,
        r#"{"alert_secs":300}"#,
        r#"{"clicks":{"all":[["Dance"]]}}"#,
    ] {
        fs::write(&path, text).unwrap();
        assert_eq!(Settings::load(&path), (Settings::default(), false), "{text}");
        assert_eq!(fs::read_to_string(path.with_file_name("settings.damaged.json")).unwrap(), text);
    }
    // Settings from a newer version are ignored, the rest is kept.
    fs::write(&path, r#"{"snap_to_taskbar":true,"duration_secs":60}"#).unwrap();
    assert_eq!(Settings::load(&path).0.duration_secs, 60);
}

/// "The button is active only near the dot": the free right end of the pill, and the inside of the ring.
#[test]
fn the_button_is_a_small_part_of_the_widget_at_every_scale() {
    for (at, h) in [((0, 0), 27), ((-1900, 300), 44), ((50, -900), 66), ((7, 9), 132)] {
        let pill = Rect::new(at.0, at.1, h * 5 / 2, h);
        let disc = Rect::new(at.0, at.1, h, h);
        let on = |r: Rect, disc| (r.x - 3..r.x + r.w + 3).flat_map(|x| (r.y - 3..r.y + r.h + 3).map(move |y| (x, y))).filter(|p| is_on_button(r, disc, *p)).count() as f32;
        assert_eq!(on(pill, false), (h * h) as f32, "one square at the right end");
        assert!(is_on_button(pill, false, (pill.x + pill.w - 1, pill.y)) && !is_on_button(pill, false, (pill.x + pill.w - h - 1, pill.y + 1)));
        let inside = std::f32::consts::PI * (15.0 / 44.0 * h as f32).powi(2);
        assert!((on(disc, true) / inside - 1.0).abs() < 0.08, "a circle within the ring");
        assert!(is_on_button(disc, true, (disc.x + h / 2, disc.y + h / 2)) && !is_on_button(disc, true, (disc.x + 2, disc.y + h / 2)));
    }
}
