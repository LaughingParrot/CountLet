//! Runs the whole app without a desktop: made-up time, screens and input, and folders and a registry of its own.
//! Each scenario has a process to itself, so they run side by side and a crash or a standstill is found as well.

use super::super::App;
use crate::{
    diag,
    win::{clock, hub::News, pretend::Desktop},
    CardWindow, CoverWindow, Live, MenuWindow, PageName, RestWindow,
};
use countlet_core::{engine::State, settings::{Settings, Tour}};
use slint::{
    platform::{
        software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType},
        EventLoopProxy, Platform, WindowAdapter,
    },
    ComponentHandle, EventLoopError, PhysicalSize, PlatformError,
};
use std::{
    cell::{Cell, RefCell},
    fs,
    path::{Path, PathBuf},
    process::Command,
    rc::{Rc, Weak},
    sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        Mutex,
    },
    time::{Duration, Instant},
};
use windows::{
    core::HSTRING,
    Win32::System::Registry::{RegCreateKeyW, RegDeleteKeyW, RegDeleteTreeW, RegOverridePredefKey, HKEY, HKEY_CURRENT_USER},
};

/// Holds the name of the scenario in the process that runs it.
const INSIDE: &str = "COUNTLET_SCENARIO";
const REGISTRY: &str = "Software\\CountLetTests";
/// Every scenario takes far less. After this long it stands still.
const PATIENCE: Duration = Duration::from_secs(90);
const FRAME: (u32, u32) = (860, 690);

/// A test of the whole app. With `closed`, the app is not open yet, so that its files can be prepared.
macro_rules! scenario {
    ($(#[$note:meta])* $name:ident, closed |$d:ident| $body:block) => {
        $(#[$note])*
        #[test]
        fn $name() {
            $crate::app::scenarios::desk::alone(concat!(module_path!(), "::", stringify!($name)), |$d| $body);
        }
    };
    ($(#[$note:meta])* $name:ident, |$d:ident| $body:block) => {
        scenario!($(#[$note])* $name, closed |$d| {
            $d.open();
            $body
        });
    };
}
pub(super) use scenario;

/// Runs the scenario in a new process, or here if this is that process.
pub fn alone(path: &str, scenario: impl FnOnce(&Desk)) {
    let name = path.split_once("::").map_or(path, |(_, rest)| rest);
    if std::env::var(INSIDE).is_ok_and(|n| n == name) {
        let desk = Desk::new(PathBuf::from(std::env::var_os("APPDATA").unwrap()).parent().unwrap());
        scenario(&desk);
        desk.draw();
        return desk.close();
    }
    let folder = std::env::temp_dir().join(format!("countlet {} {}", std::process::id(), name.replace("::", " ")));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    let said = fs::File::create(folder.join("said.txt")).unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([name, "--exact", "--include-ignored", "--nocapture", "--test-threads=1"])
        .env(INSIDE, name)
        .env("APPDATA", folder.join("Roaming"))
        .env("LOCALAPPDATA", folder.join("Local"))
        .stdout(said.try_clone().unwrap())
        .stderr(said)
        .spawn()
        .unwrap();
    let start = Instant::now();
    let end = loop {
        match child.try_wait().unwrap() {
            Some(end) => break Some(end),
            None if start.elapsed() > PATIENCE => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    };
    let root = HSTRING::from(REGISTRY);
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(format!("{REGISTRY}\\{}", child.id())));
        // Only once no other scenario uses it.
        let _ = RegDeleteKeyW(HKEY_CURRENT_USER, &root);
    }
    let said = String::from_utf8_lossy(&fs::read(folder.join("said.txt")).unwrap()).into_owned();
    let _ = fs::remove_dir_all(&folder);
    let how = end.map_or("it stood still".to_owned(), |e| e.to_string());
    assert!(end.is_some_and(|e| e.success()), "{how}\n{said}");
    assert!(said.contains("1 passed"), "no scenario has this name: {name}\n{said}");
}

/// From now on, what this process reads and writes in the user's part of the registry is somewhere else.
fn use_own_registry() {
    unsafe {
        let mut key = HKEY::default();
        RegCreateKeyW(HKEY_CURRENT_USER, &HSTRING::from(format!("{REGISTRY}\\{}", std::process::id())), &mut key).ok().unwrap();
        RegOverridePredefKey(HKEY_CURRENT_USER, Some(key)).ok().unwrap();
    }
}

// ---- Slint without a screen ----

type Task = Box<dyn FnOnce() + Send>;
static TASKS: Mutex<Vec<Task>> = Mutex::new(Vec::new());
static QUIT: AtomicBool = AtomicBool::new(false);

struct Loop;

impl EventLoopProxy for Loop {
    fn quit_event_loop(&self) -> Result<(), EventLoopError> {
        QUIT.store(true, SeqCst);
        Ok(())
    }

    fn invoke_from_event_loop(&self, task: Task) -> Result<(), EventLoopError> {
        TASKS.lock().unwrap().push(task);
        Ok(())
    }
}

#[derive(Default)]
struct Papers(RefCell<Vec<Weak<MinimalSoftwareWindow>>>);

struct Paper(Rc<Desktop>, Rc<Papers>);

impl Platform for Paper {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        let w = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        self.1 .0.borrow_mut().push(Rc::downgrade(&w));
        Ok(w)
    }

    fn duration_since_start(&self) -> Duration {
        self.0.awake.get()
    }

    fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> {
        Some(Box::new(Loop))
    }
}

// ---- What a scenario does ----

pub struct Desk {
    pub win: Rc<Desktop>,
    papers: Rc<Papers>,
    folder: PathBuf,
    app: RefCell<Option<Rc<App>>>,
    crashes: Cell<bool>,
}

/// Every page of the settings window.
pub const PAGES: [PageName; 13] = [
    PageName::General,
    PageName::Alerts,
    PageName::Shortcuts,
    PageName::Ticklet,
    PageName::Position,
    PageName::Clicks,
    PageName::Tracking,
    PageName::Report,
    PageName::Ai,
    PageName::Reminders,
    PageName::Focus,
    PageName::Sleep,
    PageName::Help,
];

pub const SECOND: Duration = Duration::from_secs(1);
pub const MINUTE: Duration = Duration::from_secs(60);
pub const HOUR: Duration = Duration::from_secs(3600);

impl Desk {
    fn new(folder: &Path) -> Desk {
        use_own_registry();
        // A Wednesday morning at ten.
        let win = Desktop::enter(clock::midnight(2026, 12, 16).unwrap() + 10 * 3_600_000);
        let papers = Rc::<Papers>::default();
        slint::platform::set_platform(Box::new(Paper(win.clone(), papers.clone()))).unwrap();
        Desk { win, papers, folder: folder.into(), app: RefCell::default(), crashes: Cell::new(false) }
    }

    pub fn settings_file(&self) -> PathBuf {
        self.folder.join("Roaming\\CountLet\\settings.json")
    }

    /// For the database, the log and what browsers need.
    pub fn local(&self) -> PathBuf {
        self.folder.join("Local\\CountLet")
    }

    /// Settings that an earlier time has left.
    pub fn prepare(&self, change: impl FnOnce(&mut Settings)) {
        let mut s = Settings { tour: Tour::Seen, ..Default::default() };
        change(&mut s);
        s.save(&self.settings_file()).unwrap();
    }

    /// Opens the app as `main` does. The user knows it already.
    pub fn open(&self) {
        if !self.settings_file().exists() {
            self.prepare(|_| {});
        }
        self.open_as_it_is();
    }

    /// The same for somebody who may be new.
    pub fn open_as_it_is(&self) {
        QUIT.store(false, SeqCst);
        let last = diag::start(&self.local().join("Logs"));
        self.crashes.set(last.is_some());
        let app = App::new(self.settings_file(), self.local().join("usage.db")).unwrap();
        app.start(last).unwrap();
        app.window_is_ready();
        self.app.replace(Some(app));
        self.settle();
    }

    /// Whether it said at the start that it had crashed.
    pub fn knows_of_crash(&self) -> bool {
        self.crashes.get()
    }

    /// Closes the app as `main` does, and checks that nothing of it stays behind.
    pub fn close(&self) {
        let Some(app) = self.app.take() else { return };
        app.end();
        diag::end();
        self.settle();
        let gone = Rc::downgrade(&app);
        drop(app);
        assert!(gone.upgrade().is_none(), "something keeps the closed app alive");
    }

    /// The process ends without a word, as after a power cut.
    pub fn vanish(&self) {
        TASKS.lock().unwrap().clear();
        self.app.take();
    }

    pub fn app(&self) -> Rc<App> {
        self.app.borrow().clone().expect("the app is open")
    }

    pub fn has_quit(&self) -> bool {
        QUIT.load(SeqCst)
    }

    // ---- Time ----

    /// Does what is due now.
    pub fn settle(&self) {
        for _ in 0..1000 {
            slint::platform::update_timers_and_animations();
            let tasks = std::mem::take(&mut *TASKS.lock().unwrap());
            if tasks.is_empty() {
                return;
            }
            tasks.into_iter().for_each(|t| t());
        }
        panic!("it never comes to rest");
    }

    /// Lets time pass, from one timer to the next.
    pub fn run(&self, time: Duration) {
        // Timers are due at a whole millisecond after something has happened.
        let end = self.win.awake.get() + time + Duration::from_millis(3);
        loop {
            self.settle();
            let now = self.win.awake.get();
            let next = slint::platform::duration_until_next_timer_update().unwrap_or(Duration::MAX);
            if now >= end {
                return;
            }
            self.win.awake.set(now.saturating_add(next.max(Duration::from_millis(1))).min(end));
        }
    }

    /// The computer sleeps, and its user comes back.
    pub fn sleep(&self, time: Duration) {
        self.win.asleep.set(self.win.asleep.get() + time);
        self.news(News::Surroundings);
    }

    /// From here on the calendar shows the real date, as the thread that records does.
    pub fn use_real_clock(&self) {
        let real = std::time::SystemTime::UNIX_EPOCH.elapsed().unwrap().as_millis() as i64;
        self.win.wall.set(self.win.wall.get() + real - self.win.utc());
    }

    /// Waits for another thread. The made-up time stands still meanwhile.
    pub fn until(&self, what: &str, done: impl Fn() -> bool) {
        let start = Instant::now();
        loop {
            self.settle();
            if done() {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "waited in vain until {what}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    // ---- What Windows and the user do ----

    pub fn call(&self, on: bool) {
        self.win.in_call.set(on);
        self.news(News::Call(on));
    }

    pub fn news(&self, n: News) {
        self.app().news(n);
        self.settle();
    }

    /// A click on the button of the widget with these keys.
    pub fn click(&self, keys: (bool, bool)) {
        let r = self.app().stage.body.shape();
        self.click_at((r.x + r.w - r.h / 2, r.y + r.h / 2), keys);
    }

    pub fn click_at(&self, at: (i32, i32), (ctrl, shift): (bool, bool)) {
        self.win.mouse.set(at);
        self.win.keys.set((ctrl, shift));
        let ui = &self.app().stage.body.ui;
        ui.invoke_pressed();
        ui.invoke_released();
        self.win.keys.set((false, false));
        self.settle();
    }

    /// Drags the widget by its middle.
    pub fn drag(&self, by: (i32, i32)) {
        let app = self.app();
        let ui = &app.stage.body.ui;
        let r = app.stage.body.shape();
        let from = (r.x + r.w / 2, r.y + r.h / 2);
        self.win.mouse.set(from);
        self.win.button.set(true);
        ui.invoke_pressed();
        for part in 1..=4 {
            self.win.mouse.set((from.0 + by.0 * part / 4, from.1 + by.1 * part / 4));
            ui.invoke_dragged();
            self.run(Duration::from_millis(16));
        }
        self.win.button.set(false);
        ui.invoke_released();
        self.settle();
    }

    pub fn open_settings(&self) {
        self.app().views.open_settings();
        self.settle();
    }

    pub fn close_settings(&self) {
        let s = self.app().views.settings.borrow().as_ref().map(|s| s.clone_strong());
        s.expect("the settings window is open").invoke_dismiss();
        self.settle();
    }

    pub fn page(&self) -> PageName {
        self.app().views.settings.borrow().as_ref().expect("the settings window is open").get_page()
    }

    /// The menu of the tray icon.
    pub fn menu(&self) -> Option<MenuWindow> {
        self.app().views.menu.borrow().as_ref().map(|m| m.clone_strong())
    }

    /// What the settings window, or else the quick panel, shows and can do.
    pub fn live<T>(&self, f: impl FnOnce(&Live) -> T) -> T {
        let app = self.app();
        let settings = app.views.settings.borrow().as_ref().map(|s| s.clone_strong());
        let answer = match settings {
            Some(s) => f(&s.global::<Live>()),
            None => {
                let p = app.views.panel.borrow().as_ref().map(|p| p.clone_strong()).expect("a window is open");
                f(&p.global::<Live>())
            }
        };
        self.settle();
        answer
    }

    /// The same in the quick panel, which is opened for it.
    pub fn live_in_panel(&self, f: impl FnOnce(&Live)) {
        self.app().dialogs.open_panel();
        self.live(f);
        self.app().dialogs.open_panel();
        self.settle();
    }

    /// Draws every open window, which also works out its whole layout.
    pub fn draw(&self) {
        let papers: Vec<_> = self.papers.0.borrow().iter().filter_map(Weak::upgrade).collect();
        for p in papers {
            p.set_size(PhysicalSize::new(FRAME.0, FRAME.1));
            p.request_redraw();
            let mut pixels = vec![PremultipliedRgbaColor::default(); (FRAME.0 * FRAME.1) as usize];
            p.draw_if_needed(|r| {
                r.render(&mut pixels, FRAME.0 as usize);
            });
        }
        self.settle();
    }

    /// The mouse in the window that was opened last, pressed or not.
    pub fn point(&self, at: (f32, f32), press: Option<bool>) {
        use slint::platform::{PointerEventButton, WindowEvent};
        let p = self.papers.0.borrow().iter().rev().find_map(Weak::upgrade).expect("a window is open");
        let position = slint::LogicalPosition::new(at.0, at.1);
        p.dispatch_event(WindowEvent::PointerMoved { position });
        let button = PointerEventButton::Left;
        match press {
            Some(true) => p.dispatch_event(WindowEvent::PointerPressed { position, button }),
            Some(false) => p.dispatch_event(WindowEvent::PointerReleased { position, button }),
            None => {}
        }
    }

    /// The mouse wheel over the page of the window that was opened last, to its end.
    pub fn scroll_down(&self) {
        let p = self.papers.0.borrow().iter().rev().find_map(Weak::upgrade).expect("a window is open");
        let position = slint::LogicalPosition::new(500.0, 400.0);
        p.dispatch_event(slint::platform::WindowEvent::PointerScrolled { position, delta_x: 0.0, delta_y: -5000.0 });
        self.settle();
    }

    /// Keeps what the window that was opened last looks like, twice as large.
    pub fn picture(&self, name: &str, (w, h): (u32, u32)) {
        let p = self.papers.0.borrow().iter().rev().find_map(Weak::upgrade).expect("a window is open");
        p.dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged { scale_factor: 2.0 });
        p.set_size(PhysicalSize::new(w * 2, h * 2));
        self.run(Duration::from_millis(400));
        self.snapshot(name);
    }

    /// What the window that was opened last looks like in this moment, with its width and height.
    pub fn pixels(&self) -> (Vec<slint::Rgb8Pixel>, u32, u32) {
        let p = self.papers.0.borrow().iter().rev().find_map(Weak::upgrade).expect("a window is open");
        let PhysicalSize { width: w, height: h, .. } = p.size();
        p.request_redraw();
        let mut pixels = vec![slint::Rgb8Pixel::default(); (w * h) as usize];
        p.draw_if_needed(|r| {
            r.render(&mut pixels, w as usize);
        });
        (pixels, w, h)
    }

    /// On a screen with this scale and in this size.
    pub fn resize(&self, scale: f32, (w, h): (u32, u32)) {
        let p = self.papers.0.borrow().iter().rev().find_map(Weak::upgrade).expect("a window is open");
        p.dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged { scale_factor: scale });
        p.set_size(PhysicalSize::new((w as f32 * scale) as u32, (h as f32 * scale) as u32));
    }

    /// The same as it is in this moment.
    pub fn snapshot(&self, name: &str) {
        let (pixels, w, h) = self.pixels();
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/pictures");
        fs::create_dir_all(&folder).unwrap();
        let mut file = format!("P6 {w} {h} 255\n").into_bytes();
        file.extend(pixels.iter().flat_map(|p| [p.r, p.g, p.b]));
        fs::write(folder.join(format!("{name}.ppm")), file).unwrap();
    }

    // ---- What can be seen ----

    pub fn state(&self) -> State {
        self.app().timing.state()
    }

    /// The seconds on the widget.
    pub fn secs(&self) -> u64 {
        self.app().timing.view().secs
    }

    /// The small message beside the widget.
    pub fn said(&self) -> String {
        self.win.message.borrow().upgrade().map(|m| m.get_text().to_string()).unwrap_or_default()
    }

    pub fn card(&self) -> Option<CardWindow> {
        self.win.card.borrow().upgrade()
    }

    pub fn card_name(&self) -> String {
        self.card().map(|c| c.get_name().to_string()).unwrap_or_default()
    }

    /// Chooses the main button of the card, or the other one.
    pub fn answer_card(&self, main: bool) {
        self.card().expect("a card is open").invoke_answered(main.into());
        self.settle();
    }

    /// The pause screens that are open.
    pub fn covers(&self) -> Vec<CoverWindow> {
        self.win.covers.borrow().iter().filter_map(|w| w.upgrade()).collect()
    }

    /// The screens of a break that are open.
    pub fn rests(&self) -> Vec<RestWindow> {
        self.win.rests.borrow().iter().filter_map(|w| w.upgrade()).collect()
    }

    pub fn cover(&self) -> Option<CoverWindow> {
        self.covers().pop()
    }

    /// The question at the top of a page.
    pub fn question(&self) -> String {
        self.live(|l| l.get_question_title().to_string())
    }

    /// 1 is the main answer, 2 the other one and 0 the way back.
    pub fn answer(&self, n: i32) {
        self.live(|l| l.invoke_answer_question(n));
    }

    /// The settings as the file has them, once they are saved. Without any change there is no file.
    pub fn kept(&self) -> Settings {
        self.run(Duration::from_millis(600));
        fs::read(self.settings_file()).map_or(Settings::default(), |b| serde_json::from_slice(&b).unwrap())
    }

    pub fn log(&self) -> String {
        fs::read_to_string(self.local().join("Logs\\countlet.log")).unwrap_or_default()
    }
}
