//! TickLet in the plants and in the water of the settings window.

use super::desk::{alone, scenario, Desk};
use crate::Plants;
use slint::ComponentHandle;
use std::time::Duration;

const FRAME: Duration = Duration::from_millis(16);
/// TickLet in the settings window, by its left end.
const HOME: (f32, f32) = (275.0, 57.0);

fn plants<T>(d: &Desk, f: impl FnOnce(&Plants) -> T) -> T {
    let s = d.app().views.settings.borrow().as_ref().map(|s| s.clone_strong()).expect("the settings window is open");
    f(&s.global::<Plants>())
}

fn open(d: &Desk, moves: bool) {
    d.win.plants.set(Some(moves));
    d.open_settings();
    d.draw();
    d.run(FRAME * 3);
}

/// Drags in so many frames.
fn drag(d: &Desk, from: (f32, f32), to: (f32, f32), frames: u8) {
    for i in 1..=frames {
        let part = f32::from(i) / f32::from(frames);
        d.point((from.0 + (to.0 - from.0) * part, from.1 + (to.1 - from.1) * part), None);
        d.run(FRAME);
    }
}

fn until_home(d: &Desk) {
    for _ in 0..600 {
        d.run(FRAME);
        if !plants(d, |p| p.get_flies()) {
            return;
        }
    }
    panic!("it never comes home");
}

scenario!(it_leaves_the_plants_for_the_water_and_comes_back, |d| {
    open(d, true);
    assert!(plants(d, |p| p.get_still().size().width > 0 && p.get_hold().w > 0.0 && p.get_depth() == 0.0));
    d.point(HOME, Some(true));
    drag(d, HOME, (500.0, 70.0), 6);
    assert_eq!(plants(d, |p| p.get_depth()), 0.0, "in the status area there is no water");
    drag(d, (500.0, 70.0), (520.0, 420.0), 12);
    let deep = plants(d, |p| (p.get_depth(), p.get_hold().w));
    assert!(deep.0 > 0.2 && deep.1 == 0.0, "{deep:?}");
    d.point((520.0, 420.0), Some(false));
    assert!(plants(d, |p| p.get_flies()));
    until_home(d);
    assert_eq!(d.live(|l| l.get_seat()), -1);
    d.run(Duration::from_secs(12));
    assert!(plants(d, |p| p.get_hold().w > 0.0 && p.get_depth() == 0.0 && p.get_edge().w == 0.0));
});

scenario!(into_the_title_bar_and_home_again, |d| {
    open(d, true);
    d.point(HOME, Some(true));
    drag(d, HOME, (500.0, 15.0), 8);
    d.point((500.0, 15.0), Some(false));
    until_home(d);
    let seat = d.live(|l| l.get_seat());
    assert!((0..=100).contains(&seat), "{seat}");
    let at = plants(d, |p| (p.get_x() + 232.0, p.get_y()));
    d.point(at, Some(true));
    drag(d, at, (700.0, 80.0), 8);
    d.point((700.0, 80.0), Some(false));
    until_home(d);
    assert_eq!(d.live(|l| l.get_seat()), -1);
});

scenario!(without_movement_the_plants_only_hang_there, |d| {
    open(d, false);
    assert!(plants(d, |p| p.get_still().size().width > 0 && p.get_hold().w > 0.0));
    d.point(HOME, Some(true));
    drag(d, HOME, (520.0, 420.0), 6);
    d.point((520.0, 420.0), Some(false));
    assert!(plants(d, |p| !p.get_flies() && p.get_depth() == 0.0), "TickLet stays in the status area");
    d.close_settings();
});

#[test]
#[ignore = "makes pictures to look at"]
fn pictures() {
    alone(concat!(module_path!(), "::pictures"), |d| {
        d.win.plants.set(Some(true));
        d.open();
        d.live_in_panel(|l| l.invoke_toggle_run());
        for (theme, shape, name) in [(2, 0, "dark"), (1, 0, "light"), (2, 1, "disc")] {
            let began = std::time::Instant::now();
            d.open_settings();
            d.app().views.open_page(crate::PageName::Alerts);
            d.live(|l| {
                l.invoke_choose_theme(theme);
                l.invoke_choose_shape(shape);
                l.invoke_place_seat(-1);
            });
            let take = |step: &str| d.snapshot(&format!("plants-{name}-{step}"));
            d.picture(&format!("plants-{name}-0-rest"), (860, 690));
            println!("{name}: opened after {:?}", began.elapsed());
            let began = std::time::Instant::now();
            d.point(HOME, Some(true));
            drag(d, HOME, (430.0, 62.0), 30);
            take("1-drag");
            drag(d, (430.0, 62.0), (500.0, 135.0), 16);
            take("2-tear");
            drag(d, (500.0, 135.0), (560.0, 300.0), 40);
            drag(d, (560.0, 300.0), (440.0, 420.0), 40);
            take("3-deep");
            d.point((440.0, 420.0), Some(false));
            (0..36).for_each(|_| d.run(FRAME));
            take("4-fish");
            for i in 0..600 {
                d.run(FRAME);
                if plants(d, |p| p.get_hold().w > 0.0) {
                    println!("{name}: caught after {i}");
                    break;
                }
            }
            (0..12).for_each(|_| d.run(FRAME));
            take("5-caught");
            until_home(d);
            println!("{name}: all of it took {:?}", began.elapsed());
            d.point(HOME, Some(true));
            drag(d, HOME, (640.0, 75.0), 40);
            d.point((640.0, 75.0), Some(false));
            (0..34).for_each(|_| d.run(FRAME));
            take("6-birds-home");
            until_home(d);
            d.point(HOME, Some(true));
            drag(d, HOME, (420.0, 20.0), 30);
            d.point((420.0, 20.0), Some(false));
            (0..7).for_each(|_| d.run(FRAME));
            take("7-birds-seat");
            until_home(d);
            d.run(Duration::from_secs(6));
            take("8-seated");
            d.live(|l| l.invoke_place_seat(-1));
            d.close_settings();
        }
    });
}

/// Records everything that can happen, for `.superpowers/film.py`: the upper part of the window, 30 pictures a second.
#[test]
#[ignore = "records a film"]
fn film() {
    use std::{cell::RefCell, fs::File, io::{BufWriter, Write}};
    alone(concat!(module_path!(), "::film"), |d| {
        d.win.plants.set(Some(true));
        d.open();
        d.live_in_panel(|l| l.invoke_toggle_run());
        let shape = i32::from(std::env::var("FILM").is_ok_and(|s| s == "disc"));
        d.open_settings();
        d.app().views.open_page(crate::PageName::Alerts);
        d.live(|l| {
            l.invoke_choose_theme(2);
            l.invoke_choose_shape(shape);
        });
        d.resize(1.25, (860, 520));
        d.run(Duration::from_secs(8));
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/pictures");
        let out = RefCell::new(BufWriter::new(File::create(folder.join("film.rgb")).unwrap()));
        let notes = RefCell::new(BufWriter::new(File::create(folder.join("film.txt")).unwrap()));
        let (mouse, odd, spent) = (RefCell::new((HOME.0 + 30.0, HOME.1 + 190.0, false)), RefCell::new(false), RefCell::new((0_u32, Duration::ZERO)));
        let frame = |text: &str| {
            let began = std::time::Instant::now();
            d.run(FRAME);
            let mut s = spent.borrow_mut();
            *s = (s.0 + 1, s.1 + began.elapsed());
            let skip = odd.replace_with(|o| !*o);
            if !skip {
                let (pixels, w, h) = d.pixels();
                pixels.iter().for_each(|p| out.borrow_mut().write_all(&[p.r, p.g, p.b]).unwrap());
                let m = mouse.borrow();
                writeln!(notes.borrow_mut(), "{w} {h} {} {} {} {text}", m.0, m.1, u8::from(m.2)).unwrap();
            }
        };
        let wait = |secs: f32, text: &str| (0..(secs * 60.0) as u32).for_each(|_| frame(text));
        // The hand speeds up and slows down again.
        let go = |to: (f32, f32), secs: f32, text: &str| {
            let (from, n) = (*mouse.borrow(), (secs * 60.0) as u32);
            for i in 1..=n {
                let t = i as f32 / n as f32;
                let t = t * t * (3.0 - 2.0 * t);
                let at = (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
                (mouse.borrow_mut().0, mouse.borrow_mut().1) = at;
                d.point(at, None);
                frame(text);
            }
        };
        let press = |on: bool| {
            mouse.borrow_mut().2 = on;
            let m = *mouse.borrow();
            d.point((m.0, m.1), Some(on));
        };
        let home = |text: &str| {
            for _ in 0..500 {
                frame(text);
                if !plants(d, |p| p.get_flies()) {
                    break;
                }
            }
        };
        let hold = (HOME.0 + if shape == 1 { 10.0 } else { 0.0 }, HOME.1);
        wait(0.8, "TickLet rests in the plants");
        go(hold, 0.7, "TickLet rests in the plants");
        press(true);
        go((420.0, 66.0), 0.9, "The plants follow it");
        go((330.0, 52.0), 0.6, "The plants follow it");
        go((500.0, 72.0), 0.7, "The plants follow it");
        go((540.0, 190.0), 0.6, "Out of the status area: they tear, and water comes");
        go((640.0, 300.0), 0.9, "Deeper: more blue, and every option stays clear");
        go((430.0, 430.0), 1.3, "Deeper: more blue, and every option stays clear");
        wait(0.5, "Deeper: more blue, and every option stays clear");
        press(false);
        home("Let go: fish bring it up, birds carry it home");
        wait(1.2, "At home in the plants again");
        go(hold, 0.6, "At home in the plants again");
        press(true);
        go((470.0, 22.0), 0.9, "To the title bar");
        press(false);
        home("Birds place it in the title bar");
        wait(1.4, "In the title bar");
        let at = plants(d, |p| (p.get_x() + 232.0, p.get_y()));
        go(at, 0.4, "In the title bar");
        press(true);
        go((690.0, 78.0), 0.8, "Out again, far from its place");
        press(false);
        home("Birds pick it up and take it home");
        wait(1.0, "Birds pick it up and take it home");
        go((725.0, 63.0), 0.6, "Pause");
        d.live(|l| l.invoke_toggle_run());
        wait(6.5, "Paused: autumn comes");
        d.live(|l| l.invoke_toggle_run());
        wait(2.8, "It goes on: green again");
        let s = spent.borrow();
        println!("FILM one step takes {:?} of 16 ms, without drawing the window", s.1 / s.0);
    });
}
