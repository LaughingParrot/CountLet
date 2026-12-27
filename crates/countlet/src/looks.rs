//! What TickLet looks like, checked pixel by pixel at the usual display scales.

use crate::{IconKind, WidgetState, WidgetWindow};
use slint::{
    platform::{
        software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType},
        Platform, WindowAdapter, WindowEvent,
    },
    ComponentHandle, ModelRc, PhysicalSize, PlatformError, SharedString, VecModel,
};
use std::{cell::Cell, rc::Rc, time::Duration};

/// Time goes on only when it is told to.
struct Still(Rc<MinimalSoftwareWindow>, Rc<Cell<Duration>>);

impl Platform for Still {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }

    fn duration_since_start(&self) -> Duration {
        self.1.get()
    }
}

const ROOM: (f32, f32) = (218.0, 100.0);
/// The shape lies here in its window: from the right edge, and from the top.
const SIDE: f32 = 24.0;
const TOP: f32 = 20.0;
const LONG: Duration = Duration::from_secs(1);

struct Look {
    paper: Rc<MinimalSoftwareWindow>,
    time: Rc<Cell<Duration>>,
    ui: WidgetWindow,
    digits: Rc<VecModel<SharedString>>,
    scale: f32,
}

/// Red, green, blue and how solid it is.
type Pixel = [u8; 4];

impl Look {
    fn new() -> Self {
        let paper = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        let time = Rc::new(Cell::new(LONG));
        slint::platform::set_platform(Box::new(Still(paper.clone(), time.clone()))).unwrap();
        let ui = WidgetWindow::new().unwrap();
        let digits = Rc::new(VecModel::from(["", "", "", "", "1", "2", ":", "3", "4"].map(SharedString::from).to_vec()));
        ui.set_digits(ModelRc::from(digits.clone()));
        ui.set_time_width(59.3);
        ui.set_state(WidgetState::Running);
        ui.set_fraction(0.5);
        ui.set_dark(true);
        ui.show().unwrap();
        let look = Look { paper, time, ui, digits, scale: 1.0 };
        look.pass(LONG);
        look
    }

    fn at_scale(&mut self, scale: f32) {
        self.scale = scale;
        self.paper.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: scale });
        self.paper.set_size(PhysicalSize::new((ROOM.0 * scale) as u32, (ROOM.1 * scale) as u32));
        self.pass(LONG);
    }

    fn pass(&self, by: Duration) {
        // In steps, because one movement can start another.
        for _ in 0..10 {
            self.time.set(self.time.get() + by / 10);
            slint::platform::update_timers_and_animations();
        }
    }

    fn picture(&self) -> Vec<Pixel> {
        slint::platform::update_timers_and_animations();
        let (w, h) = ((ROOM.0 * self.scale) as usize, (ROOM.1 * self.scale) as usize);
        let mut pixels = vec![PremultipliedRgbaColor::default(); w * h];
        self.paper.request_redraw();
        self.paper.draw_if_needed(|r| {
            r.render(&mut pixels, w);
        });
        pixels.iter().map(|p| [p.red, p.green, p.blue, p.alpha]).collect()
    }

    /// The pixel at this place, in the units of the drawing: from the right end of the shape, and from its top.
    fn at(&self, picture: &[Pixel], from_right: f32, down: f32) -> Pixel {
        let x = ((ROOM.0 - SIDE - from_right) * self.scale) as usize;
        let y = ((TOP + down) * self.scale) as usize;
        picture[y * (ROOM.0 * self.scale) as usize + x]
    }
}

fn is_near(a: Pixel, (r, g, b): (u8, u8, u8)) -> bool {
    a[3] > 250 && [(a[0], r), (a[1], g), (a[2], b)].iter().all(|(x, y)| x.abs_diff(*y) < 14)
}

/// Nothing to see. The window has a trace of colour everywhere, see `redraw` in `widget.slint`.
fn is_empty(p: Pixel) -> bool {
    p[3] <= 1
}

const GREEN: (u8, u8, u8) = (0x10, 0xb9, 0x81);
const BODY: (u8, u8, u8) = (0x0d, 0x0e, 0x11);

#[test]
fn a_new_digit_is_there_in_the_next_picture() {
    use slint::Model;
    let mut l = Look::new();
    l.at_scale(1.0);
    let before = l.picture();
    l.digits.set_row_data(8, "5".into());
    let now = l.picture();
    l.pass(LONG);
    assert!(before != now && now == l.picture());
}

#[test]
fn the_ring_reaches_the_edge_of_the_disc() {
    let mut l = Look::new();
    l.ui.set_disc(true);
    l.ui.set_fraction(1.0);
    for scale in [1.0, 1.25, 1.5, 2.0] {
        l.at_scale(scale);
        let p = l.picture();
        // The middle of the pixel lies a little inside of the edge.
        assert!(is_near(l.at(&p, 1.0 + 0.5 / scale, 22.0), GREEN), "{scale}: {:?}", l.at(&p, 1.0 + 0.5 / scale, 22.0));
        assert!(is_near(l.at(&p, 3.0, 22.0), GREEN), "{scale}: {:?}", l.at(&p, 3.0, 22.0));
        assert!(is_near(l.at(&p, 5.5, 22.0), BODY), "{scale}: {:?}", l.at(&p, 5.5, 22.0));
        // Outside there is only the shadow.
        for out in [1.5, 3.0] {
            let [r, g, b, solid] = l.at(&p, -out, 22.0);
            assert!((r, g, b) == (0, 0, 0) && solid < 90, "{scale}: {:?}", [r, g, b, solid]);
        }
    }
}

#[test]
fn only_the_filled_part_shines() {
    let mut l = Look::new();
    // The right half of the ring is empty.
    l.ui.set_disc(true);
    l.at_scale(2.0);
    let (right, left) = (0.9, 43.1);
    let calm = l.picture();
    l.ui.set_breathes(true);
    for _ in 0..3 {
        l.pass(Duration::from_millis(600));
    }
    let bright = l.picture();
    let [r, g, b, _] = l.at(&calm, right, 22.0);
    assert!(is_near(l.at(&bright, right, 22.0), (r, g, b)), "the empty part: {:?}", l.at(&bright, right, 22.0));
    assert!(l.at(&bright, left, 22.0)[1] > l.at(&calm, left, 22.0)[1] + 20, "the filled part");
    // The light around it.
    let green = |p: Pixel| p[1] > p[0].saturating_add(8);
    assert!(green(l.at(&bright, 44.0 + 1.5, 22.0)), "{:?}", l.at(&bright, 44.0 + 1.5, 22.0));
    assert!(!green(l.at(&bright, -1.5, 22.0)), "{:?}", l.at(&bright, -1.5, 22.0));
    // The disc itself stays as it is, close to the ring too.
    for x in [6.0, 10.0, 14.0, 30.0, 34.0, 38.0] {
        assert_eq!(l.at(&bright, x, 22.0), l.at(&calm, x, 22.0), "{x}");
    }
}

#[test]
fn time_up_has_one_broken_ring() {
    let mut l = Look::new();
    l.ui.set_disc(true);
    l.ui.set_state(WidgetState::TimeUp);
    l.ui.set_action(IconKind::Dot);
    l.at_scale(2.0);
    let p = l.picture();
    let red = |p: Pixel| p[0] > 120 && p[0] > 2 * p[1];
    assert!(red(l.at(&p, 1.8, 22.0)), "{:?}", l.at(&p, 1.8, 22.0));
    assert!(red(l.at(&p, 22.0, 22.0)), "the dot");
    assert!(is_near(l.at(&p, 22.0 - 10.85, 22.0), BODY), "nothing in between");
    assert!(!red(l.at(&p, 22.0, 1.8)), "the gap above");
}

#[test]
fn the_line_of_the_pill_lies_outside_it_and_goes_with_the_quiet_look() {
    let mut l = Look::new();
    for scale in [1.0, 1.5] {
        l.at_scale(scale);
        let p = l.picture();
        assert!(is_near(l.at(&p, 60.0, 0.5), BODY), "{scale}: the body has no line of its own");
        let line = l.at(&p, 60.0, -0.5);
        assert!(line[0] > 20 && line[3] < 160, "{scale}: {line:?}");
        // All of it lies in the part of the window that Windows shows: 5 px around the shape.
        assert!(is_empty(l.at(&p, 60.0, -6.5)) && is_empty(l.at(&p, 60.0, 44.0 + 6.5)), "{scale}");
    }
    l.ui.set_quiet(true);
    l.pass(LONG);
    let p = l.picture();
    assert!(is_empty(l.at(&p, 45.0, -0.7)) && is_empty(l.at(&p, 45.0, 45.5)));
}

#[test]
fn minimal_has_no_fill() {
    let mut l = Look::new();
    l.ui.set_quiet(true);
    l.ui.set_minimal(true);
    l.at_scale(2.0);
    let dot = |l: &Look| l.at(&l.picture(), 12.0, 22.0);
    let p = l.picture();
    for (x, y) in [(22.0, 5.0), (60.0, 3.0), (100.0, 22.0), (3.0, 22.0)] {
        assert!(is_empty(l.at(&p, x, y)), "{x} {y}: {:?}", l.at(&p, x, y));
    }
    assert!(is_near(dot(&l), GREEN), "{:?}", dot(&l));
    l.ui.set_state(WidgetState::Paused);
    assert!(is_near(dot(&l), (0xea, 0xaa, 0x14)));
    l.ui.set_state(WidgetState::Ready);
    assert!(is_near(dot(&l), (0xaa, 0xb2, 0xc2)));
    l.ui.set_state(WidgetState::Running);
    l.ui.set_low(true);
    l.pass(LONG);
    assert!(is_near(dot(&l), (0xff, 0x5c, 0x7c)));
    // The disc is the same with it.
    l.ui.set_disc(true);
    l.pass(LONG);
    let with = l.picture();
    l.ui.set_minimal(false);
    l.pass(LONG);
    assert!(with == l.picture());
}

/// The mouse is on the whole message, also where one of its buttons is, and a button is no drag.
#[test]
fn a_message_knows_the_mouse_on_its_buttons() {
    use slint::{platform::PointerEventButton, LogicalPosition};
    let paper = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Still(paper.clone(), Rc::new(Cell::new(LONG))))).unwrap();
    let p = crate::PillWindow::new().unwrap();
    let (line, first, second) = ("Time for a break?".into(), "In 10 minutes".into(), "Start break".into());
    p.set_note(crate::NoteText { line, more: "50 min".into(), first, second, left: -1.0, ..Default::default() });
    p.set_still(true);
    p.set_shown(true);
    p.show().unwrap();
    let count = Rc::new(Cell::new((0, 0, -1)));
    let c = count.clone();
    p.on_pressed(move || c.set((c.get().0 + 1, c.get().1, c.get().2)));
    let c = count.clone();
    p.on_released(move || c.set((c.get().0, c.get().1 + 1, c.get().2)));
    let c = count.clone();
    p.on_answered(move |i| c.set((c.get().0, c.get().1, i)));
    p.set_open(true);
    paper.set_size(PhysicalSize::new(p.get_full_width() as u32, p.get_full_height() as u32));
    let click = |x: f32, y: f32| {
        let (position, button) = (LogicalPosition::new(x, y), PointerEventButton::Left);
        paper.dispatch_event(WindowEvent::PointerMoved { position });
        slint::platform::update_timers_and_animations();
        assert!(p.get_held(), "{x} {y}");
        paper.dispatch_event(WindowEvent::PointerPressed { position, button });
        paper.dispatch_event(WindowEvent::PointerReleased { position, button });
    };
    click(40.0, 60.0);
    assert_eq!(count.get(), (0, 0, 0));
    click(p.get_full_width() - 40.0, 60.0);
    assert_eq!(count.get(), (0, 0, 1));
    click(60.0, 20.0);
    assert_eq!(count.get(), (1, 1, 1));
}

const DESIGNS: [crate::RingDesign; 10] = {
    use crate::RingDesign::*;
    [Standard, Comet, Ticks, Water, Orbit, Seconds, Aurora, Slice, Ripple, Rainbow]
};

/// Whatever is left of the time, each design draws something else, and nothing outside of its room.
#[test]
fn every_ring_shows_how_much_is_left() {
    let mut l = Look::new();
    l.ui.set_disc(true);
    l.at_scale(1.0);
    for (i, d) in DESIGNS.into_iter().enumerate() {
        l.ui.set_design(d);
        let all: Vec<_> = [0.0, 0.001, 0.02, 0.3, 0.5, 0.75, 0.9995, 1.0].map(|f| (l.ui.set_fraction(f), l.pass(LONG), l.picture()).2).into();
        for (a, b) in [(0, 2), (2, 3), (3, 4), (4, 5), (5, 6)] {
            assert!(all[a] != all[b], "{d:?}");
        }
        for p in &all {
            assert!(is_empty(l.at(p, 22.0, -18.0)) && is_empty(l.at(p, 60.0, 22.0)), "{d:?}");
        }
        l.ui.set_stopwatch(true);
        l.ui.set_fraction(0.3);
        l.pass(LONG);
        // Water rises for both.
        assert!((all[3] == l.picture()) == (d == crate::RingDesign::Water), "{d:?}: a stopwatch fills in the other direction");
        l.ui.set_stopwatch(false);
        assert_eq!(countlet_core::settings::Design::ALL.map(crate::widget::ring::design_of)[i], d);
    }
}

#[test]
fn each_stage_has_its_colour() {
    use crate::widget::ring::inks_of;
    let mut l = Look::new();
    l.ui.set_disc(true);
    l.at_scale(1.0);
    let s = countlet_core::settings::Stages::OFFERED[1].1;
    l.ui.set_inks(inks_of(s));
    for (f, n) in [(1.0, 0), (0.51, 0), (0.5, 1), (0.26, 1), (0.2, 2), (0.09, 3)] {
        for stopwatch in [false, true] {
            l.ui.set_stopwatch(stopwatch);
            l.ui.set_fraction(if stopwatch { 1.0 - f } else { f });
            l.pass(LONG);
            let [r, g, b] = s.colours[n];
            // The dot in the middle.
            assert!(is_near(l.at(&l.picture(), 22.0, 22.0), (r, g, b)), "{f} {stopwatch}");
        }
    }
}

/// TickLet runs, gets the mouse in a bar and grows, in small steps. Gives a picture of each.
fn film(design: crate::RingDesign, minimal: bool, disc: bool, repaint: RepaintBufferType) -> Vec<Vec<PremultipliedRgbaColor>> {
    let paper = MinimalSoftwareWindow::new(repaint);
    let time = Rc::new(Cell::new(LONG));
    slint::platform::set_platform(Box::new(Still(paper.clone(), time.clone()))).unwrap();
    let ui = WidgetWindow::new().unwrap();
    ui.set_digits(ModelRc::new(VecModel::from(["", "", "", "1", "2", ":", "3", "4"].map(SharedString::from).to_vec())));
    ui.set_design(design);
    ui.set_minimal(minimal);
    ui.set_disc(disc);
    ui.set_state(WidgetState::Running);
    ui.set_dark(true);
    ui.set_fraction(0.6);
    ui.set_quiet(true);
    ui.set_size(0.7);
    ui.set_breathes(true);
    ui.show().unwrap();
    const SCALE: f32 = 1.5;
    let (w, h) = ((ROOM.0 * SCALE) as u32, (ROOM.1 * SCALE) as u32);
    paper.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: SCALE });
    paper.set_size(PhysicalSize::new(w, h));
    let mut pixels = vec![PremultipliedRgbaColor::default(); (w * h) as usize];
    let mut all = Vec::new();
    for i in 0..200 {
        match i {
            30 => {
                ui.set_quiet(false);
                ui.set_size(1.0);
            }
            60 => ui.set_fraction(0.8),
            90 => ui.set_fraction(0.5),
            120 => {
                ui.set_quiet(true);
                ui.set_size(0.7);
            }
            150 => {
                ui.set_quiet(false);
                ui.set_disc(false);
                ui.set_size(1.0);
                ui.set_action(IconKind::Pause);
            }
            _ => {}
        }
        time.set(time.get() + Duration::from_millis(30));
        slint::platform::update_timers_and_animations();
        paper.draw_if_needed(|r| {
            r.render(&mut pixels, w as usize);
        });
        all.push(pixels.clone());
    }
    all
}

/// Only what has changed is drawn again. That must look as if all of it was, or edges of old pictures stay behind.
#[test]
fn drawing_only_what_has_changed_leaves_nothing_behind() {
    use crate::RingDesign::{Comet, Orbit, Rainbow, Ripple, Standard, Water};
    let cases = [(Standard, false, false), (Standard, true, false), (Standard, false, true), (Comet, false, true), (Orbit, false, true), (Ripple, false, true), (Water, false, true), (Rainbow, false, true)];
    std::thread::scope(|s| {
        let all = cases.map(|(d, minimal, disc)| (d, minimal, [RepaintBufferType::NewBuffer, RepaintBufferType::ReusedBuffer].map(|r| s.spawn(move || film(d, minimal, disc, r)))));
        let mut wrong = Vec::new();
        for (d, minimal, films) in all {
            let [whole, parts] = films.map(|f| f.join().unwrap());
            let far = |x: &PremultipliedRgbaColor, y: &PremultipliedRgbaColor| [(x.red, y.red), (x.green, y.green), (x.blue, y.blue), (x.alpha, y.alpha)].iter().any(|(x, y)| x.abs_diff(*y) > 6);
            for (i, (a, b)) in whole.iter().zip(&parts).enumerate() {
                let at: Vec<usize> = a.iter().zip(b).enumerate().filter(|(_, (x, y))| far(x, y)).map(|(p, _)| p).collect();
                if let Some(first) = at.first() {
                    if let Some(to) = std::env::var_os("FILM") {
                        let both: Vec<u8> = a.iter().chain(b).flat_map(|p| [p.red, p.green, p.blue]).collect();
                        std::fs::write(std::path::Path::new(&to).join(format!("{d:?}-{i}.raw")), both).unwrap();
                    }
                    let wide = (ROOM.0 * 1.5) as usize;
                    let (x, y) = (at.iter().map(|p| p % wide), at.iter().map(|p| p / wide));
                    wrong.push(format!("{d:?}, minimal {minimal}, picture {i}: {} pixels at {}-{} {}-{}", at.len(), x.clone().min().unwrap(), x.max().unwrap(), first / wide, y.max().unwrap()));
                }
            }
        }
        assert!(wrong.is_empty(), "{} pictures: {:#?}", wrong.len(), wrong);
    });
}

/// `cargo test -p countlet what_each_ring_costs -- --ignored --nocapture`: the numbers in `pages/ring.rs`.
#[test]
#[ignore = "takes a while, and wants an idle computer"]
fn what_each_ring_costs() {
    use windows::Win32::{Foundation::FILETIME, System::Threading::{GetCurrentThread, GetThreadTimes}};
    let used = || {
        let [mut a, mut b, mut kernel, mut user] = [FILETIME::default(); 4];
        unsafe { GetThreadTimes(GetCurrentThread(), &mut a, &mut b, &mut kernel, &mut user) }.unwrap();
        let ms = |t: FILETIME| (f64::from(t.dwHighDateTime) * 4_294_967_296.0 + f64::from(t.dwLowDateTime)) / 10_000.0;
        ms(kernel) + ms(user)
    };
    let paper = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    let time = Rc::new(Cell::new(LONG));
    slint::platform::set_platform(Box::new(Still(paper.clone(), time.clone()))).unwrap();
    let ui = WidgetWindow::new().unwrap();
    let digits: Vec<SharedString> = ["", "", "", "1", "2", ":", "3", "4"].map(Into::into).to_vec();
    ui.set_digits(ModelRc::new(VecModel::from(digits)));
    ui.set_disc(true);
    ui.set_state(WidgetState::Running);
    ui.set_dark(true);
    ui.set_fraction(0.6);
    ui.show().unwrap();
    const SCALE: f32 = 1.5;
    let (w, h) = ((ROOM.0 * SCALE) as u32, (ROOM.1 * SCALE) as u32);
    paper.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: SCALE });
    paper.set_size(PhysicalSize::new(w, h));
    let mut pixels = vec![PremultipliedRgbaColor::default(); (w * h) as usize];
    // Time goes on in steps of 20 ms, for so many seconds.
    let mut run = |secs: u32| {
        for _ in 0..secs * 50 {
            time.set(time.get() + Duration::from_millis(20));
            slint::platform::update_timers_and_animations();
            paper.draw_if_needed(|r| {
                r.render(&mut pixels, w as usize);
            });
        }
    };
    let cores = std::thread::available_parallelism().unwrap().get() as f64;
    for breathes in [false, true] {
        ui.set_breathes(breathes);
        for d in DESIGNS {
            ui.set_design(d);
            run(3);
            let before = used();
            run(36);
            println!("{d:?} {} {:.3}% of all {cores} cores", if breathes { "moves" } else { "still" }, (used() - before) / 36.0 / 10.0 / cores);
        }
    }
}
