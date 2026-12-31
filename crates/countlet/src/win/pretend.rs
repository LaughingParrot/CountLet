//! A made-up Windows for the tests of the whole app in `src/scenarios`: its clock, screens, mouse, clipboard and
//! sounds. It answers only on the thread that made it, and only in tests, so nothing there touches the real desktop.

use super::screens::Screen;
use crate::{CardWindow, CoverWindow, AroundWindow, InboxWindow, MessageWindow, PillWindow, QuestionWindow, RestWindow, TailWindow};
use countlet_core::{
    finding::{self, Level},
    gaps::Bar,
    geometry::{overlap, Rect},
    settings::{kept_for, SnapSettings},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};
use windows::{
    core::w,
    Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{CreateWindowExW, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE},
    },
};

/// Where the taskbar is.
pub const TASKBAR: Rect = Rect { x: 0, y: 1032, w: 1920, h: 48 };

/// What sort of window it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Titled,
    /// Without a title bar, such as the floating widget of another app.
    Bare,
    /// It belongs to another window, such as Save.
    Dialog,
    /// Of Windows itself and only there for a moment, such as Search.
    Passing,
}

/// An app of another program.
#[derive(Debug, Clone)]
pub struct Other {
    pub frame: Rect,
    pub minimised: bool,
    pub kind: Kind,
    /// What can be read of its title bar.
    pub bar: Option<Bar>,
}

pub struct Desktop {
    /// Time since the start, without the time asleep.
    pub awake: Cell<Duration>,
    pub asleep: Cell<Duration>,
    /// UTC in milliseconds at the start. Changing it is the same as changing the clock in Windows.
    pub wall: Cell<i64>,
    pub idle: Cell<Duration>,
    pub screens: RefCell<Vec<Screen>>,
    pub mouse: Cell<(i32, i32)>,
    pub caret: Cell<Option<(i32, i32)>>,
    pub button: Cell<bool>,
    /// The mouse is on a window of another app.
    pub mouse_elsewhere: Cell<bool>,
    /// Ctrl and Shift.
    pub keys: Cell<(bool, bool)>,
    pub settings_minimised: Cell<bool>,
    pub settings_maximised: Cell<bool>,
    pub settings_frame: Cell<Rect>,
    /// Whether the widget was cloaked last.
    pub concealed: Cell<bool>,
    /// Whether the widget belongs to the taskbar.
    pub in_taskbar: Cell<bool>,
    /// How often a window went above everything else.
    pub raised: Cell<u32>,
    /// The other apps have light title bars.
    pub light_titles: Cell<bool>,
    /// Start or Search is open, so Windows holds the taskbar above everything.
    pub taskbar_lifted: Cell<bool>,
    /// What is in front is only a picture of the screen, for a screenshot.
    pub frozen: Cell<bool>,
    pub other: RefCell<Option<Other>>,
    /// Windows of other apps that are not in front.
    pub behind: RefCell<Vec<(HWND, Other)>>,
    /// Those that lie above everything, the last one highest.
    pub on_top: RefCell<Vec<(HWND, Other)>>,
    /// The taskbar can be seen although an app fills the screen.
    pub taskbar_above: Cell<bool>,
    pub clipboard: RefCell<Option<String>>,
    pub clipboard_busy: Cell<bool>,
    /// What was opened in another program, and whether Windows can do that.
    pub opened: RefCell<Vec<String>>,
    pub can_open: Cell<bool>,
    /// The sound that plays, until when, and how many were played so far.
    pub sound: RefCell<Option<(String, Duration)>>,
    pub rung: Cell<u32>,
    /// Another program has every shortcut that CountLet asks for.
    pub keys_taken: Cell<bool>,
    /// CountLet has the Esc key for itself.
    pub esc_ours: Cell<bool>,
    /// The latest of the small windows. They are gone once they have closed.
    pub card: RefCell<slint::Weak<CardWindow>>,
    /// The oldest first.
    pub covers: RefCell<Vec<slint::Weak<CoverWindow>>>,
    pub message: RefCell<slint::Weak<MessageWindow>>,
    pub pill: RefCell<slint::Weak<PillWindow>>,
    /// What TickLet says by growing.
    pub tail: RefCell<slint::Weak<TailWindow>>,
    /// The messages below TickLet.
    pub inbox: RefCell<slint::Weak<InboxWindow>>,
    /// The question about a page of the browser.
    pub question: RefCell<slint::Weak<QuestionWindow>>,
    /// The panel around TickLet.
    pub around: RefCell<slint::Weak<AroundWindow>>,
    /// The website in the app in front.
    pub site: RefCell<Option<String>>,
    /// What the user has answered to the reminders.
    pub replied: RefCell<Vec<countlet_core::care::Reply>>,
    /// No list of apps comes. It would also have those that are open on this computer.
    pub no_lists: Cell<bool>,
    /// The app in front is a game.
    pub in_game: Cell<bool>,
    /// Another app uses the microphone or the camera.
    pub in_call: Cell<bool>,
    /// The dark cover while TickLet is placed by hand.
    pub placing: RefCell<slint::Weak<crate::PlacingWindow>>,
    /// The screens of a break, and whether everything is quiet for it.
    pub rests: RefCell<Vec<slint::Weak<RestWindow>>>,
    pub calm: Cell<bool>,
    /// The break has the keyboard, and how often it took it from another app.
    pub keys_kept: Cell<bool>,
    pub taken: Cell<u32>,
    /// The screens have no colours.
    pub gray: Cell<bool>,
    /// Windows shows animations.
    pub animated: Cell<bool>,
    /// Where a window of CountLet was put last.
    pub put_at: Cell<Rect>,
    /// The message that grows out of TickLet, with the part behind it, and whether it is out of sight.
    pub tail_at: Cell<Rect>,
    pub tail_away: Cell<bool>,
    /// The file names of apps with a window.
    pub open_apps: RefCell<Vec<String>>,
    /// What the browsers with the extension were told.
    pub statuses: RefCell<Vec<countlet_core::extension::Status>>,
    pub replies: RefCell<Vec<(isize, countlet_core::extension::Reply)>>,
    /// The window of the tray icon is there, Windows shows the icon, and how often it was asked to.
    pub tray_window: Cell<bool>,
    pub tray_icon: Cell<bool>,
    pub tray_added: Cell<u32>,
    /// What the tray icon says.
    pub tip: RefCell<String>,
    /// How often the window for choosing a sound was opened.
    pub chooses: Cell<u32>,
    /// What can be read of the taskbar. Nothing while Explorer does not run.
    pub taskbar: RefCell<Option<Bar>>,
    /// The titles in the notification centre. Nothing if CountLet has no entry there.
    pub notes: RefCell<Option<Vec<String>>>,
    /// The user has turned the notes of CountLet off in Windows.
    pub notes_blocked: Cell<bool>,
    /// How many of them popped up, and the names of those that are still there.
    pub popped: Cell<u32>,
    pub note_tags: RefCell<Vec<String>>,
    /// How often the screen was looked at for a quiet place.
    /// The kind of window that the other app has.
    pub class: Cell<&'static str>,
    /// The first way that finds anything there.
    pub answers: Cell<Level>,
    /// What a way finds instead of the free space of the bar.
    pub finds: RefCell<std::collections::BTreeMap<Level, Vec<(i32, i32)>>>,
    /// What was found, while the apps are slow. It is told only when the test does so.
    pub late: RefCell<Option<Vec<super::reader::Found>>>,
    /// Every way that was tried.
    pub ways: RefCell<Vec<Level>>,
    /// The windows of CountLet are missing in screenshots.
    pub hidden: Cell<bool>,
    /// The bar tells that nothing in it is free.
    pub full_bar: Cell<bool>,
    /// This copy was put here by the installer.
    pub installed: Cell<bool>,
    /// The apps whose icons were looked for.
    pub icons_wanted: RefCell<Vec<String>>,
    /// What GitHub answers. Nothing without a network.
    pub release: RefCell<Option<countlet_core::update::Release>>,
    pub lookups: Cell<u32>,
    pub loads: Cell<u32>,
    pub can_load: Cell<bool>,
    /// The versions whose installer was started, and whether Windows allows it.
    pub installs: RefCell<Vec<String>>,
    /// The last one has a window.
    pub install_shown: Cell<bool>,
    pub can_install: Cell<bool>,
    own: HWND,
    others: Cell<HWND>,
    pub bar: HWND,
}

thread_local!(static HERE: RefCell<Option<Rc<Desktop>>> = const { RefCell::new(None) });

pub fn here() -> Option<Rc<Desktop>> {
    HERE.with_borrow(Clone::clone)
}

/// A real window that nobody can see, so that whatever is done to it does no harm.
fn hidden() -> HWND {
    let none = (WINDOW_EX_STYLE(0), WINDOW_STYLE(0));
    unsafe { CreateWindowExW(none.0, w!("STATIC"), None, none.1, 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None) }.unwrap()
}

/// What the apps in it are called.
pub const EDITOR: &str = "editor.exe";

impl Desktop {
    /// One screen of 1920 x 1080 with a taskbar, on the morning of the given time.
    pub fn enter(wall: i64) -> Rc<Desktop> {
        let d = Rc::new(Desktop {
            awake: Cell::new(Duration::from_secs(1000)),
            asleep: Cell::default(),
            wall: Cell::new(wall - 1_000_000),
            idle: Cell::default(),
            screens: RefCell::new(vec![Screen::new(Rect::new(0, 0, 1920, 1080), Rect::new(0, 0, 1920, 1032), true)]),
            mouse: Cell::new((960, 900)),
            caret: Cell::default(),
            button: Cell::default(),
            mouse_elsewhere: Cell::default(),
            late: RefCell::default(),
            keys: Cell::default(),
            settings_minimised: Cell::default(),
            settings_maximised: Cell::default(),
            settings_frame: Cell::new(Rect::new(530, 171, 860, 690)),
            concealed: Cell::default(),
            in_taskbar: Cell::default(),
            raised: Cell::default(),
            light_titles: Cell::default(),
            taskbar_lifted: Cell::default(),
            frozen: Cell::default(),
            tray_window: Cell::new(true),
            tray_icon: Cell::new(true),
            tray_added: Cell::default(),
            other: RefCell::default(),
            behind: RefCell::default(),
            on_top: RefCell::default(),
            taskbar_above: Cell::default(),
            clipboard: RefCell::default(),
            clipboard_busy: Cell::default(),
            opened: RefCell::default(),
            can_open: Cell::new(true),
            sound: RefCell::default(),
            rung: Cell::default(),
            keys_taken: Cell::default(),
            esc_ours: Cell::default(),
            card: RefCell::default(),
            covers: RefCell::default(),
            message: RefCell::default(),
            pill: RefCell::default(),
            tail: RefCell::default(),
            inbox: RefCell::default(),
            question: RefCell::default(),
            around: RefCell::default(),
            site: RefCell::default(),
            replied: RefCell::default(),
            no_lists: Cell::default(),
            in_game: Cell::default(),
            in_call: Cell::default(),
            placing: RefCell::default(),
            rests: RefCell::default(),
            calm: Cell::default(),
            keys_kept: Cell::default(),
            taken: Cell::default(),
            gray: Cell::default(),
            animated: Cell::default(),
            put_at: Cell::new(Rect::new(0, 0, 0, 0)),
            tail_at: Cell::new(Rect::new(0, 0, 0, 0)),
            tail_away: Cell::default(),
            open_apps: RefCell::default(),
            statuses: RefCell::default(),
            replies: RefCell::default(),
            tip: RefCell::default(),
            chooses: Cell::default(),
            taskbar: RefCell::default(),
            notes: RefCell::default(),
            notes_blocked: Cell::default(),
            popped: Cell::default(),
            note_tags: RefCell::default(),
            class: Cell::new("Editor"),
            answers: Cell::new(Level::Ask),
            finds: RefCell::default(),
            ways: RefCell::default(),
            full_bar: Cell::default(),
            hidden: Cell::default(),
            installed: Cell::default(),
            icons_wanted: RefCell::default(),
            release: RefCell::default(),
            lookups: Cell::default(),
            loads: Cell::default(),
            can_load: Cell::new(true),
            installs: RefCell::default(),
            install_shown: Cell::default(),
            can_install: Cell::new(true),
            own: hidden(),
            others: Cell::new(hidden()),
            bar: hidden(),
        });
        HERE.set(Some(d.clone()));
        d
    }

    pub fn now(&self) -> Duration {
        self.awake.get() + self.asleep.get()
    }

    pub fn utc(&self) -> i64 {
        self.wall.get() + self.now().as_millis() as i64
    }

    /// Every window of CountLet.
    pub fn own(&self) -> HWND {
        self.own
    }

    /// The window of the other app, whether it is there or not.
    pub fn others(&self) -> HWND {
        self.others.get()
    }

    /// The other app is in front, with this frame.
    pub fn show_other(&self, frame: Rect, bar: Option<Bar>) {
        self.other.replace(Some(Other { frame, minimised: false, kind: Kind::Titled, bar }));
    }

    /// Something lies above everything, and the app in front stays in front.
    pub fn lay_on_top(&self, frame: Rect, kind: Kind) -> HWND {
        let h = hidden();
        self.on_top.borrow_mut().push((h, Other { frame, minimised: false, kind, bar: None }));
        h
    }

    /// The windows above this one that lie over a part of it, the front one first.
    pub fn above(&self, window: HWND, part: Rect, settings: Option<HWND>) -> Vec<(HWND, Rect)> {
        let mut all: Vec<(HWND, Rect)> = self.on_top.borrow().iter().rev().map(|(h, o)| (*h, o.frame)).collect();
        if self.front().is_none() {
            all.extend(settings.filter(|h| self.is_open(*h)).and_then(|h| Some((h, self.frame(h)?))));
        }
        all.extend(self.front().and_then(|h| Some((h, self.frame(h)?))));
        all.extend(self.behind.borrow().iter().rev().filter(|(_, o)| !o.minimised).map(|(h, o)| (*h, o.frame)));
        all.into_iter().take_while(|(h, _)| *h != window).filter(|(_, f)| overlap(*f, part)).collect()
    }

    pub fn kind(&self, h: HWND) -> Option<Kind> {
        self.app(h).map(|o| o.kind)
    }

    /// The windows of other apps, the front one first.
    pub fn in_order(&self) -> Vec<HWND> {
        let behind: Vec<HWND> = self.behind.borrow().iter().rev().map(|(h, _)| *h).collect();
        self.front().into_iter().chain(behind).collect()
    }

    /// Changes a window of another app, wherever it is.
    pub fn change(&self, h: HWND, f: impl FnOnce(&mut Other)) {
        if h == self.others.get() {
            if let Some(o) = self.other.borrow_mut().as_mut() {
                return f(o);
            }
        }
        if let Some((_, o)) = self.behind.borrow_mut().iter_mut().find(|(w, _)| *w == h) {
            f(o);
        }
    }

    /// The other app closes, and one that was behind it is in front.
    pub fn show_next(&self, frame: Rect, bar: Option<Bar>) {
        self.others.set(hidden());
        self.show_other(frame, bar);
    }

    /// Another app comes to the front, and the one before stays open behind it.
    pub fn show_above(&self, frame: Rect, bar: Option<Bar>) {
        self.behind.borrow_mut().extend(self.other.take().map(|o| (self.others.get(), o)));
        self.show_next(frame, bar);
    }

    /// CountLet takes the keyboard. The other app stays open behind it.
    pub fn keep_front(&self) {
        self.taken.set(self.taken.get() + 1);
        if let Some(o) = self.other.take() {
            self.behind.borrow_mut().push((self.others.replace(hidden()), o));
        }
    }

    /// This app has the keyboard again.
    pub fn return_to(&self, h: HWND) {
        let mut behind = self.behind.borrow_mut();
        if let Some(i) = behind.iter().position(|(w, _)| *w == h) {
            let (w, o) = behind.remove(i);
            self.others.set(w);
            self.other.replace(Some(o));
        }
    }

    /// The other app with this window.
    fn app(&self, h: HWND) -> Option<Other> {
        let front = self.other.borrow().clone().filter(|_| h == self.others.get());
        let find = |all: &RefCell<Vec<(HWND, Other)>>| all.borrow().iter().find(|(w, _)| *w == h).map(|(_, o)| o.clone());
        front.or_else(|| find(&self.behind)).or_else(|| find(&self.on_top))
    }

    /// Windows closes one of them, if it is there.
    pub fn close_app(&self, h: HWND) -> bool {
        if h == self.others.get() {
            return self.other.take().is_some();
        }
        let mut behind = self.behind.borrow_mut();
        let before = behind.len();
        behind.retain(|(w, _)| *w != h);
        behind.len() < before
    }

    pub fn is_other(&self, h: HWND) -> bool {
        self.app(h).is_some()
    }

    pub fn is_open(&self, h: HWND) -> bool {
        match h == self.own {
            true => !self.settings_minimised.get(),
            false if h == self.bar => self.taskbar.borrow().is_some(),
            false => self.is_other(h) && !self.is_minimised(h),
        }
    }

    pub fn is_minimised(&self, h: HWND) -> bool {
        self.app(h).is_some_and(|o| o.minimised)
    }

    /// The other app, if it can be seen.
    pub fn front(&self) -> Option<HWND> {
        Some(self.others.get()).filter(|h| self.is_open(*h))
    }

    pub fn frame(&self, h: HWND) -> Option<Rect> {
        match h == self.own {
            // Windows lets a maximised window reach over the edges.
            true if self.settings_maximised.get() => Some(Rect::new(-8, -8, 1936, 1048)),
            true => Some(self.settings_frame.get()),
            false if h == self.bar => self.taskbar.borrow().as_ref().map(|_| TASKBAR),
            false => self.app(h).map(|o| o.frame),
        }
    }

    /// What the reader of the bars would find. With `positions` the app does not answer when it is asked.
    pub fn read_bar(&self, window: isize, what: super::reader::For, rules: &super::reader::Rules) -> (String, super::reader::Look, Level) {
        use super::reader::Look;
        if window == self.bar.0 as isize {
            let bar = self.taskbar.borrow().clone().map_or(Look::Unknown, Look::Bar);
            return (SnapSettings::TASKBAR.into(), bar, Level::Positions);
        }
        let Some(other) = self.app(HWND(window as _)) else { return (String::new(), Look::Unknown, Level::Ask) };
        let ways = finding::ways(rules.finding, kept_for(&rules.levels, EDITOR), self.class.get());
        self.ways.borrow_mut().extend(&ways);
        let height = other.bar.as_ref().map_or(32, |b| b.height);
        let whole = || Bar { width: other.frame.w, top: 0, height, free: vec![(0, other.frame.w - 140)], dark: None };
        for way in ways {
            let found = match way {
                Level::Hand if what == super::reader::For::Hand => Some(other.bar.clone().filter(|b| !b.free.is_empty()).unwrap_or_else(whole)),
                Level::Hand => Some(whole()),
                w if w < self.answers.get() => None,
                w => other.bar.clone().map(|b| match self.finds.borrow().get(&w) {
                    Some(free) => Bar { free: free.clone(), ..b },
                    None => b,
                }),
            };
            if let Some(b) = found {
                return (EDITOR.into(), Look::Bar(b), way);
            }
        }
        if self.full_bar.get() {
            return (EDITOR.into(), Look::Full, Level::Ask);
        }
        (EDITOR.into(), Look::Unknown, Level::Ask)
    }

    pub fn screen_at(&self, (x, y): (i32, i32)) -> Option<Screen> {
        let far = |s: &Screen| {
            let gap = |p: i32, from: i32, len: i32| i64::from((from - p).max(p - (from + len - 1)).max(0));
            gap(x, s.all.x, s.all.w).pow(2) + gap(y, s.all.y, s.all.h).pow(2)
        };
        self.screens.borrow().iter().copied().min_by_key(far)
    }

    pub fn scale_at(&self, _: (i32, i32)) -> f32 {
        1.0
    }

    /// The other app covers a whole screen.
    pub fn fills(&self, screen: Rect) -> Option<HWND> {
        self.front().filter(|h| self.frame(*h) == Some(screen) && !self.frozen.get())
    }

    pub fn play(&self, file: &str, length: Duration) {
        self.sound.replace(Some((file.into(), self.now() + length)));
        self.rung.set(self.rung.get() + 1);
    }

    /// The sound that can be heard now.
    pub fn heard(&self) -> Option<String> {
        self.sound.borrow().as_ref().filter(|(_, end)| self.now() < *end).map(|(file, _)| file.clone())
    }
}
