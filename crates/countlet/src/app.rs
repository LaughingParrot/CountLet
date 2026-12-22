//! Joins the rules, the interface and Windows.

use crate::{
    dialogs::Dialogs,
    usage::{Report, Usage},
    win::{
        clock,
        hotkeys::Hotkeys,
        hub::{self, News},
        sound, theme, window,
    },
    IconKind, MessageWindow, WidgetState, WidgetWindow,
};
use countlet_core::{
    clicks::{hover_icon, no_action_message, refused_message, Click, ClickAction, Column, HoverIcon},
    engine::{Action, Engine, Event, Mode, Refused, State, View},
    format::time_text,
    geometry::{self, Anchor, Rect},
    settings::{set_aside, Command, Settings, Shape},
    usage::Ended,
};
use slint::{
    winit_030::{winit::event::WindowEvent, EventResult, WinitWindowAccessor},
    CloseRequestResponse, ComponentHandle, Model, ModelRc, PhysicalPosition, SharedString, Timer, TimerMode, VecModel,
};
use std::{
    cell::{Cell, RefCell},
    io,
    path::PathBuf,
    rc::{Rc, Weak},
    time::{Duration, Instant},
};
use windows::Win32::Foundation::HWND;

/// Room for "100:00:00". Unused places stay empty, so digits keep their place from the right.
const PLACES: usize = 9;
const HEIGHT: f32 = 44.0;
const DRAG_START: f32 = 4.0;
/// A release normally arrives at once. After this long it is lost, for example to a lock screen.
const RELEASE_LOST: Duration = Duration::from_millis(150);
const MESSAGE_TIME: Duration = Duration::from_millis(2000);
const MESSAGE_FADE: Duration = Duration::from_millis(300);
const SAVE_AGAIN: Duration = Duration::from_millis(1500);

struct Drag {
    mouse: (i32, i32),
    shape: Rect,
    moving: bool,
    /// When the button was first seen up although no release had arrived.
    up_since: Option<Instant>,
}

pub struct App {
    me: Weak<App>,
    ui: WidgetWindow,
    digits: Rc<VecModel<SharedString>>,
    engine: RefCell<Engine>,
    settings: RefCell<Settings>,
    path: PathBuf,
    /// An unreadable settings file is still in place and must be moved before saving.
    in_the_way: Cell<bool>,
    /// The visible shape at its full width, in physical pixels.
    shape: Cell<Rect>,
    outline: RefCell<Vec<(Rect, i32)>>,
    /// The settings window is open and shows everything the widget would.
    hidden: Cell<bool>,
    drag: RefCell<Option<Drag>>,
    hovered: Cell<bool>,
    /// The mouse is over the working widget in the settings window.
    face_hovered: Cell<bool>,
    nudges: Cell<i32>,
    message: RefCell<Option<MessageWindow>>,
    hotkeys: RefCell<Hotkeys>,
    tick: Timer,
    key_check: Timer,
    message_end: Timer,
    outline_end: Timer,
    save_soon: Timer,
    failed_saves: Cell<u8>,
    pub dialogs: Dialogs,
    usage: RefCell<Usage<fn(Report)>>,
    usage_check: Timer,
}

fn secs(n: impl Into<u64>) -> Duration {
    Duration::from_secs(n.into())
}

impl App {
    pub fn new(path: PathBuf, usage_path: PathBuf) -> Result<Rc<Self>, Box<dyn std::error::Error>> {
        let (settings, in_the_way) = Settings::load(&path);
        let ui = window::quietly(WidgetWindow::new)?;
        let digits = Rc::new(VecModel::from(vec![SharedString::new(); PLACES]));
        ui.set_digits(ModelRc::from(digits.clone()));
        let mut engine = Engine::new(settings.mode, secs(settings.duration_secs), secs(settings.alert_secs));
        engine.set_every(secs(settings.stopwatch_every_secs), clock::now());
        let app = Rc::new_cyclic(|me| App {
            me: me.clone(),
            ui,
            digits,
            engine: engine.into(),
            settings: settings.into(),
            path,
            in_the_way: Cell::new(in_the_way),
            shape: Cell::new(Rect::new(0, 0, 0, 0)),
            outline: RefCell::default(),
            hidden: Cell::new(false),
            drag: RefCell::default(),
            hovered: Cell::new(false),
            face_hovered: Cell::new(false),
            nudges: Cell::new(0),
            message: RefCell::default(),
            hotkeys: Hotkeys::new(None).into(),
            tick: Timer::default(),
            key_check: Timer::default(),
            message_end: Timer::default(),
            outline_end: Timer::default(),
            save_soon: Timer::default(),
            failed_saves: Cell::new(0),
            dialogs: Dialogs::default(),
            usage: Usage::new(usage_path, (|r| hub::tell(News::Usage(r))) as fn(Report)).into(),
            usage_check: Timer::default(),
        });
        app.connect();
        app.listen()?;
        Ok(app)
    }

    /// A callback that does nothing once the app is gone.
    pub fn link<A: 'static>(&self, f: impl Fn(&App, A) + 'static) -> impl Fn(A) + 'static {
        let me = self.me.clone();
        move |a| {
            if let Some(app) = me.upgrade() {
                f(&app, a);
            }
        }
    }

    fn connect(&self) {
        let f = self.link(|a, ()| a.press());
        self.ui.on_pressed(move || f(()));
        let f = self.link(|a, ()| a.drag());
        self.ui.on_dragged(move || f(()));
        let f = self.link(|a, ()| a.release());
        self.ui.on_released(move || f(()));
        self.ui.on_hovered(self.link(App::hover));
        // Without its widget Countlet would go on unseen.
        self.ui.window().on_close_requested(|| {
            let _ = slint::quit_event_loop();
            CloseRequestResponse::KeepWindowShown
        });
        let f = Rc::new(self.link(|a, ()| a.rescaled()));
        self.ui.window().on_winit_window_event(move |_, e| {
            if matches!(e, WindowEvent::ScaleFactorChanged { .. }) {
                let f = f.clone();
                Timer::single_shot(Duration::ZERO, move || f(()));
            }
            EventResult::Propagate
        });
    }

    /// Receives shortcuts and news from Windows. A shortcut that is already taken is left out.
    fn listen(&self) -> windows::core::Result<()> {
        let hub = hub::start(self.link(App::news))?;
        let mut hotkeys = Hotkeys::new(Some(hub));
        for (c, k) in &self.settings.borrow().shortcuts {
            let _ = hotkeys.set(*c, *k);
        }
        self.hotkeys.replace(hotkeys);
        Ok(())
    }

    /// Shows the widget where it was last time.
    pub fn show(&self) -> Result<(), slint::PlatformError> {
        self.apply_look();
        self.refresh();
        self.settle(self.start_place());
        let (x, y) = self.window_spot(self.shape.get());
        self.ui.window().set_position(PhysicalPosition::new(x, y));
        self.ui.show()?;
        let me = self.me.clone();
        slint::spawn_local(async move {
            let Some(app) = me.upgrade() else { return };
            if app.ui.window().winit_window().await.is_ok() {
                if let Some(h) = window::handle(app.ui.window()) {
                    window::make_floating(h, false);
                    window::ignore_raw_input();
                }
                // The real scale is known only now.
                app.settle(app.start_place());
                app.place();
            }
        })
        .map_err(|e| slint::PlatformError::Other(e.to_string()))?;
        Ok(())
    }

    /// The saved place, or the top right of the main screen, at the size known so far.
    fn start_place(&self) -> Rect {
        let areas = window::work_areas();
        let main = areas.first().copied().unwrap_or(Rect::new(0, 0, 1280, 720));
        let size = self.shape_size();
        let s = self.settings.borrow();
        let wanted = match s.position {
            Some(p) => Rect::from_edge(p, size, s.fixed_edge),
            None => geometry::first_position(size, main, self.px(24.0)),
        };
        geometry::keep_visible(wanted, &areas)
    }

    // ---- What is shown ----

    pub fn view(&self) -> View {
        self.engine.borrow().view(clock::now())
    }

    /// Theme and shape.
    pub fn apply_look(&self) {
        let s = self.settings.borrow();
        self.ui.set_dark(theme::is_dark(s.theme));
        self.ui.set_disc(s.shape == Shape::Disc);
        drop(s);
        self.fill();
    }

    /// Brings everything visible up to date and sleeps until the next change.
    pub fn refresh(&self) {
        let now = clock::now();
        let event = self.engine.borrow_mut().tick(now);
        self.on_event(event);
        let v = self.engine.borrow().view(now);
        self.show_time(&v);
        self.show_icon(v.state);
        self.fill_status(&v);
        let next = self.engine.borrow().next_change(now);
        hub::backup(next);
        match next {
            // A little late is safer than a little early, which would need a second look.
            Some(wait) => {
                let f = self.link(|a, ()| a.refresh());
                self.tick.start(TimerMode::SingleShot, wait + Duration::from_millis(1), move || f(()));
            }
            None => self.tick.stop(),
        }
    }

    fn show_time(&self, v: &View) {
        let text = time_text(v.secs);
        let count = text.digits.chars().count();
        let padded = std::iter::repeat_n(SharedString::new(), PLACES.saturating_sub(count))
            .chain(text.digits.chars().skip(count.saturating_sub(PLACES)).map(SharedString::from));
        for (i, c) in padded.enumerate() {
            if self.digits.row_data(i).as_ref() != Some(&c) {
                self.digits.set_row_data(i, c);
            }
        }
        self.ui.set_time_width(time_width(&text.digits));
        self.ui.set_unit(text.unit.into());
        // Steps of half a degree: smaller ones cannot be seen and would only cause drawing.
        self.ui.set_fraction((v.fraction * 720.0).round() / 720.0);
        self.ui.set_low(v.low);
        self.ui.set_stopwatch(self.engine.borrow().mode() == Mode::Stopwatch);
        self.ui.set_alerting(v.alerting);
        self.ui.set_state(v.state.into());
        let last = v.final_time.map(time_text).map(|t| format!("{} {}", t.digits, t.unit).trim_end().to_string());
        self.ui.set_final_text(last.unwrap_or_default().into());
        self.take_size();
        self.show_face();
    }

    /// The same widget in the settings window.
    pub fn show_face(&self) {
        let ui = &self.ui;
        self.each_live(|l| {
            l.set_digits(ui.get_digits());
            l.set_time_width(ui.get_time_width());
            l.set_unit(ui.get_unit());
            l.set_low(ui.get_low());
            l.set_alerting(ui.get_alerting());
            l.set_final_text(ui.get_final_text());
            l.set_nudges(self.nudges.get());
        });
    }

    fn show_icon(&self, state: State) {
        let icon = if self.hovered.get() || self.face_hovered.get() {
            let click = self.held_click();
            let action = self.settings.borrow().clicks.table(self.engine.borrow().mode()).get(click, state);
            match hover_icon(action, click, state) {
                HoverIcon::Play => IconKind::Play,
                HoverIcon::Pause => IconKind::Pause,
                HoverIcon::Restart => IconKind::Restart,
                HoverIcon::Stop => IconKind::Stop,
                HoverIcon::Gear => IconKind::Gear,
                HoverIcon::Shape => IconKind::Shape,
                HoverIcon::GreyPause => IconKind::GreyPause,
                HoverIcon::GreyStop => IconKind::GreyStop,
                HoverIcon::GreyDot => IconKind::GreyDot,
            }
        } else {
            IconKind::Dot
        };
        self.ui.set_action(icon);
        self.each_live(|l| l.set_action(icon));
    }

    // ---- Actions ----

    fn on_event(&self, event: Option<Event>) {
        match event {
            Some(Event::TimeUp | Event::Interval) => {
                self.silence();
                let s = self.settings.borrow();
                if let Some(file) = &s.alert_sound {
                    sound::play_for(file, &self.own_sound(), self.engine.borrow().alert_length());
                }
            }
            Some(Event::AlertOver) => self.silence(),
            None => {}
        }
    }

    pub fn act(&self, a: Action) {
        let was = self.view();
        let result = self.engine.borrow_mut().apply(a, clock::now());
        self.finish(was, result);
    }

    pub fn start_or_pause(&self) {
        let was = self.view();
        let result = self.engine.borrow_mut().start_or_pause(clock::now());
        self.finish(was, result);
    }

    fn finish(&self, was: View, result: Result<Option<Event>, Refused>) {
        match result {
            Ok(event) => {
                if was.state == State::TimeUp || was.alerting {
                    self.silence();
                }
                self.on_event(event);
                self.refresh();
            }
            Err(r) => {
                let mode = self.engine.borrow().mode();
                self.refuse(refused_message(r, mode));
            },
        }
    }

    pub fn run(&self, a: ClickAction, click: Click) {
        match a {
            ClickAction::Start => self.act(Action::Start),
            ClickAction::Resume => self.act(Action::Resume),
            ClickAction::Pause => self.act(Action::Pause),
            ClickAction::Restart => self.act(Action::Restart),
            ClickAction::Stop => self.act(Action::Stop),
            ClickAction::SwitchShape => self.switch_shape(),
            ClickAction::Settings => self.open_panel(),
            ClickAction::NoAction => {
                let col = Column::from(self.view().state);
                let mode = self.engine.borrow().mode();
                let changed = self.settings.borrow().clicks.table(mode).is_changed(click, col);
                self.refuse(no_action_message(click, changed, mode));
            }
        }
    }

    pub fn switch_shape(&self) {
        {
            let mut s = self.settings.borrow_mut();
            s.shape = if s.shape == Shape::Pill { Shape::Disc } else { Shape::Pill };
        }
        self.apply_look();
        self.take_size();
        self.save();
    }

    /// Ends any current run.
    pub fn set_mode(&self, m: Mode) {
        self.silence();
        self.engine.borrow_mut().set_mode(m);
        self.settings.borrow_mut().mode = m;
        self.refresh();
        self.fill();
        self.save();
    }

    pub fn set_duration(&self, n: u32) {
        self.settings.borrow_mut().duration_secs = n;
        self.engine.borrow_mut().set_duration(secs(n));
        self.refresh();
    }

    /// How often the stopwatch alerts.
    pub fn set_every(&self, n: u32) {
        self.settings.borrow_mut().stopwatch_every_secs = n;
        self.engine.borrow_mut().set_every(secs(n), clock::now());
        self.refresh();
    }

    pub fn alert_length(&self) -> Duration {
        self.engine.borrow().alert_length()
    }

    pub fn set_alert(&self, n: u8) {
        self.settings.borrow_mut().alert_secs = n;
        self.engine.borrow_mut().set_alert(secs(n));
        self.refresh();
    }

    pub fn news(&self, n: News) {
        match n {
            News::Hotkey(id) => {
                let command = self.hotkeys.borrow().command(id);
                match command {
                    Some(Command::StartPause) => self.start_or_pause(),
                    Some(Command::Stop) => self.act(Action::Stop),
                    Some(Command::Restart) => self.act(Action::Restart),
                    Some(Command::SwitchShape) => self.switch_shape(),
                    None => {}
                }
            }
            News::TrayRightClick => self.open_settings(),
            News::Overdue => self.refresh(),
            News::OpenedAgain => match self.settings_in_view() {
                Some(h) => window::focus(h),
                None => self.ui.invoke_nudge(),
            },
            News::Key(k) => self.key_pressed(k),
            News::OwnSound(result) => self.take_own_sound(result),
            News::Usage(r) => self.usage_news(r),
            News::Ending => {
                let _ = self.save_now();
                self.end_usage();
            }
            News::KeysLost => self.stop_recording(),
            News::Surroundings => {
                self.check_usage_pause();
                self.fit_tray();
                self.apply_look();
                self.refresh();
                self.settle(self.fitted());
                self.place();
            }
        }
    }

    /// The widget makes way for the open settings window, and returns to its place afterwards.
    /// It also returns while that window is minimised, so that a running time is never out of sight.
    pub fn show_or_hide(&self) {
        let hide = self.settings_in_view().is_some();
        let Some(h) = self.handle() else { return };
        if self.hidden.replace(hide) != hide {
            window::conceal(h, hide);
            if hide {
                self.hover(false);
            }
        }
    }

    // ---- Hover and clicks ----

    fn held_click(&self) -> Click {
        let (ctrl, shift) = window::keys();
        Click::from_keys(ctrl, shift)
    }

    fn hover(&self, on: bool) {
        if self.hovered.replace(on) != on {
            self.watch_keys();
        }
    }

    /// The working widget in the settings window.
    pub fn hover_face(&self, on: bool) {
        if self.face_hovered.replace(on) != on {
            self.watch_keys();
        }
    }

    pub fn click_face(&self) {
        self.end_preview();
        self.click();
    }

    /// While the mouse is over the widget, its icon follows the keys that are held.
    fn watch_keys(&self) {
        self.show_icon(self.view().state);
        if self.hovered.get() || self.face_hovered.get() {
            let f = self.link(|a, ()| {
                // Windows can miss the moment the mouse leaves, which would keep this check running.
                let mouse = window::cursor();
                if a.hovered.get() && a.drag.borrow().is_none() && !a.shape.get().contains(mouse, a.px(4.0)) {
                    a.hovered.set(false);
                }
                let settings = a.settings_in_view().and_then(window::bounds);
                if !settings.is_some_and(|s| s.contains(mouse, 0)) {
                    a.face_hovered.set(false);
                }
                a.show_icon(a.view().state);
                if !a.hovered.get() && !a.face_hovered.get() {
                    a.key_check.stop();
                }
            });
            self.key_check.start(TimerMode::Repeated, Duration::from_millis(50), move || f(()));
        } else {
            self.key_check.stop();
        }
    }

    fn press(&self) {
        *self.drag.borrow_mut() =
            Some(Drag { mouse: window::cursor(), shape: self.shape.get(), moving: false, up_since: None });
    }

    fn drag(&self) {
        let mut drag = self.drag.borrow_mut();
        let Some(d) = drag.as_mut() else { return };
        if window::button_held() {
            d.up_since = None;
        } else if d.up_since.get_or_insert_with(Instant::now).elapsed() > RELEASE_LOST {
            let moving = d.moving;
            *drag = None;
            drop(drag);
            if moving {
                self.end_move();
            }
            return;
        }
        let mouse = window::cursor();
        let (dx, dy) = (mouse.0 - d.mouse.0, mouse.1 - d.mouse.1);
        let far = (DRAG_START * self.scale()) as i32;
        d.moving |= dx.abs().max(dy.abs()) > far;
        if d.moving {
            let r = self.with_size(d.shape);
            let to = Rect { x: r.x + dx, y: r.y + dy, ..r };
            self.shape.set(geometry::keep_visible(to, &window::work_areas()));
            self.place();
        }
    }

    fn release(&self) {
        let Some(d) = self.drag.take() else { return };
        if d.moving {
            self.end_move();
        } else {
            self.click();
        }
    }

    fn click(&self) {
        let click = self.held_click();
        let state = self.view().state;
        let action = self.settings.borrow().clicks.table(self.engine.borrow().mode()).get(click, state);
        self.run(action, click);
    }

    fn end_move(&self) {
        self.settle(self.shape.get());
        self.place();
        self.save();
    }

    // ---- The small message ----

    fn refuse(&self, text: &str) {
        self.ui.invoke_nudge();
        self.nudges.set(self.nudges.get().wrapping_add(1));
        self.show_face();
        self.show_message(text);
    }

    pub fn show_message(&self, text: &str) {
        let Ok(m) = window::quietly(MessageWindow::new) else { return };
        m.set_text(text.into());
        m.set_dark(self.ui.get_dark());
        let scale = self.scale();
        let size = (self.px(m.get_full_width()), self.px(32.0));
        // Beside the widget, or near the bottom of the settings window while that hides the widget.
        let settings = self.settings_in_view().and_then(window::bounds);
        let shape = settings.map_or(self.shape.get(), |s| Rect::new(s.x, s.y + s.h - self.px(56.0), s.w, 0));
        let areas = window::work_areas();
        let area = geometry::nearest(shape, &areas).unwrap_or(shape);
        let spot = geometry::message_spot(shape, size, area, (4.0 * scale) as i32);
        m.set_above(spot.y < shape.y);
        m.window().set_position(PhysicalPosition::new(spot.x, spot.y));
        if m.show().is_err() {
            return;
        }
        let weak = m.as_weak();
        let _ = slint::spawn_local(async move {
            let Some(m) = weak.upgrade() else { return };
            if m.window().winit_window().await.is_ok() {
                if let Some(h) = window::handle(m.window()) {
                    window::make_floating(h, true);
                }
                m.set_shown(true);
            }
        });
        if let Some(old) = self.message.replace(Some(m)) {
            let _ = old.hide();
        }
        let f = self.link(|a, ()| a.fade_message());
        self.message_end.start(TimerMode::SingleShot, MESSAGE_TIME, move || f(()));
    }

    fn fade_message(&self) {
        if let Some(m) = self.message.borrow().as_ref() {
            m.set_shown(false);
        }
        let f = self.link(|a, ()| {
            if let Some(m) = a.message.take() {
                let _ = m.hide();
            }
        });
        self.message_end.start(TimerMode::SingleShot, MESSAGE_FADE, move || f(()));
    }

    // ---- Position ----

    pub fn scale(&self) -> f32 {
        self.ui.window().scale_factor()
    }

    pub fn px(&self, logical: f32) -> i32 {
        (logical * self.scale()).round() as i32
    }

    fn handle(&self) -> Option<HWND> {
        window::handle(self.ui.window())
    }

    /// Size of the shape once any narrowing has finished.
    fn shape_size(&self) -> (i32, i32) {
        let unit = if self.ui.get_unit().is_empty() { 0.0 } else { self.ui.get_unit_w() };
        let w = if self.ui.get_disc() { HEIGHT } else { 63.0 + self.ui.get_time_width() + unit };
        (self.px(w), self.px(HEIGHT))
    }

    /// The same place with today's size; the fixed edge stays put.
    fn with_size(&self, r: Rect) -> Rect {
        geometry::resize(r, self.shape_size(), self.anchor())
    }

    /// Today's size, moved only as far as needed to stay on screen.
    fn fitted(&self) -> Rect {
        geometry::fit(self.shape.get(), self.shape_size(), self.anchor(), &window::work_areas())
    }

    /// Follows a change of size.
    fn take_size(&self) {
        let same_edge = self.with_size(self.shape.get());
        if same_edge != self.shape.get() {
            let r = self.fitted();
            if r == same_edge {
                self.shape.set(r);
            } else if self.drag.borrow().is_some() {
                // The edge is chosen again when the drag ends.
                self.shape.set(r);
                self.place();
            } else {
                self.settle(r);
                self.place();
            }
        }
        self.update_outline();
    }

    /// Another display scale: every size in pixels is different now.
    fn rescaled(&self) {
        self.take_size();
        self.place();
    }

    fn anchor(&self) -> Anchor {
        if self.ui.get_left() {
            Anchor::Left
        } else {
            Anchor::Right
        }
    }

    /// Accepts a resting place and decides which edge stays fixed from now on.
    fn settle(&self, r: Rect) {
        self.shape.set(r);
        let areas = window::work_areas();
        let left = geometry::nearest(r, &areas).is_some_and(|a| geometry::anchor_for(r, a) == Anchor::Left);
        self.ui.set_left(left);
        self.update_outline();
    }

    /// Top left of the window for a shape at `r`.
    fn window_spot(&self, r: Rect) -> (i32, i32) {
        let side = self.px(self.ui.get_side());
        let x = match self.anchor() {
            Anchor::Left => r.x - side,
            Anchor::Right => r.x + r.w + side - self.ui.window().size().width as i32,
        };
        (x, r.y - self.px(self.ui.get_top()))
    }

    fn place(&self) {
        if let Some(h) = self.handle() {
            let (x, y) = self.window_spot(self.shape.get());
            window::move_to(h, x, y);
        }
    }

    /// Where the widget can be clicked and drawn, relative to its window.
    fn outline(&self) -> Vec<(Rect, i32)> {
        let ui = &self.ui;
        let (w, h) = self.shape_size();
        let left = match self.anchor() {
            Anchor::Left => self.px(ui.get_side()),
            Anchor::Right => ui.window().size().width as i32 - self.px(ui.get_side()) - w,
        };
        // Enough for the double pulse, or for the glow of an alert.
        let edge = self.px(if ui.get_state() == WidgetState::TimeUp || ui.get_alerting() { 17.0 } else { 3.0 });
        let body = Rect::new(left - edge, self.px(ui.get_top()) - edge, w + 2 * edge, h + 2 * edge);
        let mut shapes = vec![(body, body.h / 2)];
        if ui.get_label() {
            let label = (self.px(ui.get_label_w() + 2.0), self.px(22.0));
            let r = Rect::new(left + (w - label.0) / 2, self.px(ui.get_top() + 47.0), label.0, label.1);
            shapes.push((r, r.h / 2));
        }
        shapes
    }

    /// While the shape changes, both the old and the new outline stay visible.
    fn update_outline(&self) {
        let Some(h) = self.handle() else { return };
        let new = self.outline();
        let old = self.outline.replace(new.clone());
        if old == new {
            return;
        }
        window::set_outline(h, &[old, new].concat());
        self.ui.set_redraw(!self.ui.get_redraw());
        let f = self.link(move |a, ()| window::set_outline(h, &a.outline.borrow()));
        self.outline_end.start(TimerMode::SingleShot, Duration::from_millis(400), move || f(()));
    }

    // ---- Saving ----

    /// Saves shortly after the last change, so quick changes are written once.
    pub fn save(&self) {
        self.save_after(Duration::from_millis(500));
    }

    fn save_after(&self, wait: Duration) {
        let f = self.link(|a, ()| a.save_or_say());
        self.save_soon.start(TimerMode::SingleShot, wait, move || f(()));
    }

    /// Another program may hold the file for a moment, so a failure is tried once more before it is shown.
    fn save_or_say(&self) {
        if self.save_now().is_ok() {
            self.failed_saves.set(0);
            return;
        }
        let failed = self.failed_saves.get().saturating_add(1);
        self.failed_saves.set(failed);
        match failed {
            1 => self.save_after(SAVE_AGAIN),
            2 => self.show_message("Settings could not be saved"),
            // Shown already. The next change tries again.
            _ => {}
        }
    }

    pub fn save_now(&self) -> io::Result<()> {
        self.save_soon.stop();
        if self.in_the_way.get() {
            set_aside(&self.path)?;
            self.in_the_way.set(false);
        }
        let mut s = self.settings.borrow_mut();
        s.fixed_edge = self.anchor();
        s.position = Some(self.shape.get().fixed_edge(s.fixed_edge));
        s.save(&self.path)
    }

    pub fn usage(&self) -> &RefCell<Usage<fn(Report)>> {
        &self.usage
    }

    /// Runs when a pause of usage tracking may be over.
    pub fn usage_check(&self) -> &Timer {
        &self.usage_check
    }

    /// Writes what is left, before Countlet ends.
    pub fn end_usage(&self) {
        self.usage.borrow_mut().end(Ended::Quit);
    }

    /// Where the copy of the user's own sound is kept.
    pub fn own_sound(&self) -> PathBuf {
        self.path.with_file_name("own-sound.wav")
    }

    pub fn settings(&self) -> &RefCell<Settings> {
        &self.settings
    }

    pub fn hotkeys(&self) -> &RefCell<Hotkeys> {
        &self.hotkeys
    }

    /// The visible shape, in physical pixels.
    pub fn shape(&self) -> Rect {
        self.shape.get()
    }

    pub fn run_secs(&self) -> u32 {
        self.engine.borrow().run_length().as_secs() as u32
    }

    pub fn mode(&self) -> Mode {
        self.engine.borrow().mode()
    }
}

impl From<State> for WidgetState {
    fn from(s: State) -> Self {
        match s {
            State::Ready => WidgetState::Ready,
            State::Running => WidgetState::Running,
            State::Paused => WidgetState::Paused,
            State::TimeUp => WidgetState::TimeUp,
        }
    }
}

/// Matches the character widths in `widget.slint`.
fn time_width(digits: &str) -> f32 {
    digits.chars().map(|c| if c == ':' { 6.5 } else { 13.2 }).sum()
}
