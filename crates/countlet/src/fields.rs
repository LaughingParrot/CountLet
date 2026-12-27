//! Typing a number in a real window, key by key.

use crate::{Live, PageName, PanelWindow, RingDesign, RingRow, SettingsWindow, Typing};
use slint::{
    platform::{
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
        Platform, PointerEventButton, WindowAdapter, WindowEvent,
    },
    ComponentHandle, LogicalPosition, ModelRc, PhysicalSize, PlatformError, VecModel,
};
use std::{cell::RefCell, rc::Rc};

struct Paper(Rc<MinimalSoftwareWindow>);

impl Platform for Paper {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }
}

struct Hands<W: ComponentHandle + 'static> {
    paper: Rc<MinimalSoftwareWindow>,
    ui: W,
    /// What the pages were told, in order.
    told: Rc<RefCell<Vec<String>>>,
}

impl<W: ComponentHandle + 'static> Hands<W>
where
    for<'a> Typing<'a>: slint::Global<'a, W>,
    for<'a> Live<'a>: slint::Global<'a, W>,
{
    fn new(make: impl Fn() -> W, size: (u32, u32)) -> Self {
        let paper = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(Paper(paper.clone()))).unwrap();
        let h = Hands { paper, ui: make(), told: Rc::default() };
        h.ui.show().unwrap();
        h.paper.set_size(PhysicalSize::new(size.0, size.1));
        h.paper.dispatch_event(WindowEvent::WindowActiveChanged(true));
        let l = h.ui.global::<Live>();
        l.set_minutes(25);
        let (weak, told) = (h.ui.as_weak(), h.told.clone());
        l.on_type_duration(move |h, m, s| {
            let ui = weak.unwrap();
            let l = ui.global::<Live>();
            l.set_hours(h);
            l.set_minutes(m);
            l.set_seconds(s);
            told.borrow_mut().push(format!("{h}:{m}:{s}"));
        });
        let told = h.told.clone();
        l.on_end_duration(move || told.borrow_mut().push("end".into()));
        h.settle();
        h
    }

    fn settle(&self) {
        for _ in 0..4 {
            slint::platform::update_timers_and_animations();
        }
    }

    /// As the window does it: first the field hears of the press, then what lies there.
    fn press(&self, x: f32, y: f32) {
        let (position, button) = (LogicalPosition::new(x, y), PointerEventButton::Left);
        self.paper.dispatch_event(WindowEvent::PointerMoved { position });
        self.ui.global::<Typing>().invoke_press(x, y);
        self.paper.dispatch_event(WindowEvent::PointerPressed { position, button });
        self.settle();
        self.paper.dispatch_event(WindowEvent::PointerReleased { position, button });
        self.settle();
    }

    fn keys(&self, text: &str) {
        for t in text.chars() {
            self.paper.dispatch_event(WindowEvent::KeyPressed { text: t.into() });
            self.paper.dispatch_event(WindowEvent::KeyReleased { text: t.into() });
        }
        self.settle();
    }

    fn told(&self) -> Vec<String> {
        self.told.take()
    }
}

const MINUTES: (f32, f32) = (230.0, 113.0);
const SECONDS: (f32, f32) = (310.0, 113.0);
const TILE: (f32, f32) = (60.0, 180.0);

fn panel() -> Hands<PanelWindow> {
    let h = Hands::new(|| PanelWindow::new().unwrap(), (384, 420));
    let told = h.told.clone();
    h.ui.global::<Live>().on_turn_ticklet(move |_| told.borrow_mut().push("button".into()));
    h
}

#[test]
fn a_press_on_a_button_first_ends_typing() {
    let h = panel();
    h.press(MINUTES.0, MINUTES.1);
    h.keys("15");
    assert_eq!(h.told(), ["0:1:0", "0:15:0"]);
    h.press(TILE.0, TILE.1);
    assert_eq!(h.told(), ["end", "button"], "one click, and the time counts before the button");
    h.keys("7");
    assert!(h.told().is_empty(), "nothing is marked any more");
}

#[test]
fn a_press_in_the_next_box_goes_on_typing() {
    let h = panel();
    h.press(MINUTES.0, MINUTES.1);
    h.keys("15");
    // Again in the same box, and then in the next.
    h.press(MINUTES.0 + 2.0, MINUTES.1);
    h.press(SECONDS.0, SECONDS.1);
    h.keys("30");
    assert_eq!(h.told(), ["0:1:0", "0:15:0", "0:15:3", "0:15:30"]);
    h.press(TILE.0, TILE.1);
    assert_eq!(h.told(), ["end", "button"]);
}

#[test]
fn escape_brings_the_old_time_back() {
    let h = panel();
    h.press(MINUTES.0, MINUTES.1);
    h.keys("40\u{1b}");
    assert_eq!(h.told(), ["0:4:0", "0:40:0", "0:25:0", "end"]);
    h.keys("7");
    assert!(h.told().is_empty());
}

#[test]
fn an_empty_field_keeps_the_old_time() {
    let h = panel();
    h.press(MINUTES.0, MINUTES.1);
    h.keys("\u{8}");
    assert_eq!(h.told(), ["0:25:0"]);
    h.press(TILE.0, TILE.1);
    assert_eq!((h.told(), h.ui.global::<Live>().get_minutes()), (vec!["end".into(), "button".into()], 25));
}

#[test]
fn another_window_ends_typing_and_coming_back_marks_nothing() {
    let h = panel();
    h.press(MINUTES.0, MINUTES.1);
    h.keys("15");
    h.told();
    h.paper.dispatch_event(WindowEvent::WindowActiveChanged(false));
    h.ui.global::<Typing>().invoke_leave();
    h.settle();
    assert_eq!(h.told(), ["end"]);
    h.paper.dispatch_event(WindowEvent::WindowActiveChanged(true));
    h.settle();
    h.keys("7");
    assert!(h.told().is_empty());
}

/// "1" on the way to "12" would delete data.
#[test]
fn the_days_to_keep_count_when_the_field_is_left() {
    let h = Hands::new(|| SettingsWindow::new().unwrap(), (860, 1000));
    let l = h.ui.global::<Live>();
    l.set_usage_on(true);
    l.set_keep_days(30);
    let told = h.told.clone();
    l.on_set_keep(move |y, m, d| told.borrow_mut().push(format!("keep {y} {m} {d}")));
    h.ui.set_page(PageName::Tracking);
    h.settle();
    h.press(657.0, 798.0);
    h.keys("12");
    assert!(h.told().is_empty());
    h.press(400.0, 150.0);
    assert_eq!(h.told(), ["keep 0 0 12"]);
}

/// The example on a tile must not take the click.
#[test]
fn a_click_in_the_middle_of_a_tile_chooses_the_design() {
    let h = Hands::new(|| SettingsWindow::new().unwrap(), (860, 1000));
    let l = h.ui.global::<Live>();
    let designs = [RingDesign::Standard, RingDesign::Water, RingDesign::Orbit, RingDesign::Rainbow, RingDesign::Comet];
    let rows = designs.map(|design| RingRow { design, name: format!("{design:?}").into(), note: "0.2%".into() });
    l.set_ring_designs(ModelRc::new(VecModel::from(rows.to_vec())));
    l.set_ring_open(true);
    let told = h.told.clone();
    l.on_choose_ring_design(move |i| told.borrow_mut().push(format!("design {i}")));
    h.settle();
    for (i, design) in designs.into_iter().enumerate() {
        let (column, row) = ((i % 4) as f32, (i / 4) as f32);
        for y in [390.0, 435.0] {
            h.press(381.0 + column * 88.0, y + row * 94.0);
            assert_eq!(h.told(), [format!("design {i}")], "{design:?} at {y}");
        }
    }
}
