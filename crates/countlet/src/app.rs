//! Joins the rules, the interface and Windows.

use crate::{
    away::Away,
    diag,
    dialogs::Dialogs,
    parts::{
        body::Body,
        card::Card,
        grip::{Grip, Pull, Released},
        message::Message,
        saved::Saved,
        shortcuts::Shortcuts,
    },
    snap::Snap,
    usage::{Report, Usage},
    win::{
        clock,
        hub::{self, News},
        sound, theme, toast, window,
    },
    IconKind, WidgetState,
};
use countlet_core::{
    clicks::{hover_icon, no_action_message, refused_message, Click, ClickAction, Column, HoverIcon},
    engine::{Action, Engine, Event, Mode, Refused, State, View},
    health::Problem,
    geometry::{self, Anchor, Rect},
    settings::{Command, Settings, Shape},
    usage::Ended,
};
use slint::{
    winit_030::{winit::event::WindowEvent, EventResult, WinitWindowAccessor},
    CloseRequestResponse, ComponentHandle, PhysicalPosition, Timer, TimerMode,
};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::{Rc, Weak},
    time::{Duration, Instant},
};

const DRAG_START: f32 = 4.0;
const BREAK_TIMER: Duration = Duration::from_secs(5 * 60);
/// The display was not updated in time, although the computer was awake.
const MUCH_TOO_LATE: Duration = Duration::from_secs(5);
pub struct App {
    me: Weak<App>,
    pub body: Rc<Body>,
    engine: RefCell<Engine>,
    pub saved: Rc<Saved>,
    /// The settings window is open and shows everything the widget would.
    hidden: Cell<bool>,
    grip: Grip,
    drag_check: Timer,
    hovered: Cell<bool>,
    /// The mouse is over the working widget in the settings window.
    face_hovered: Cell<bool>,
    nudges: Cell<i32>,
    message: Rc<Message>,
    pub card: Rc<Card>,
    pub shortcuts: Shortcuts,
    tick: Timer,
    /// When the display is updated next, on the clock that stands still during sleep.
    due: Cell<Option<Duration>>,
    key_check: Timer,
    pub dialogs: Dialogs,
    pub snap: Snap,
    pub away: Away,
    usage: RefCell<Usage<fn(Report)>>,
    usage_check: Timer,
}

fn secs(n: impl Into<u64>) -> Duration {
    Duration::from_secs(n.into())
}

impl App {
    pub fn new(path: PathBuf, usage_path: PathBuf) -> Result<Rc<Self>, Box<dyn std::error::Error>> {
        let saved = Saved::open(path);
        let body = Body::new()?;
        let engine = {
            let s = saved.settings().borrow();
            let mut e = Engine::new(s.mode, secs(s.duration_secs), secs(s.alert_secs));
            e.set_every(secs(s.stopwatch_every_secs), clock::now());
            e
        };
        let app = Rc::new_cyclic(|me| App {
            me: me.clone(),
            body,
            engine: engine.into(),
            saved,
            hidden: Cell::new(false),
            grip: Grip::default(),
            drag_check: Timer::default(),
            hovered: Cell::new(false),
            face_hovered: Cell::new(false),
            nudges: Cell::new(0),
            message: Rc::default(),
            card: Rc::default(),
            shortcuts: Shortcuts::default(),
            tick: Timer::default(),
            due: Cell::new(None),
            key_check: Timer::default(),
            dialogs: Dialogs::default(),
            snap: Snap::default(),
            away: Away::default(),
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

    /// The same for one that is told nothing.
    pub fn callback(&self, f: impl Fn(&App) + 'static) -> impl Fn() + 'static {
        let f = self.link(move |a, ()| f(a));
        move || f(())
    }

    fn connect(&self) {
        self.body.ui.on_pressed(self.callback(|a| a.press()));
        self.body.ui.on_dragged(self.callback(|a| a.drag()));
        self.body.ui.on_released(self.callback(|a| a.release()));
        self.body.ui.on_hovered(self.link(App::hover));
        // Without its widget Countlet would go on unseen.
        self.body.ui.window().on_close_requested(|| {
            let _ = slint::quit_event_loop();
            CloseRequestResponse::KeepWindowShown
        });
        let f = Rc::new(self.link(|a, ()| a.rescaled()));
        self.body.ui.window().on_winit_window_event(move |_, e| {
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
        self.shortcuts.listen(hub, &self.settings().borrow());
        self.check_shortcuts();
        Ok(())
    }

    /// Notes whether every shortcut works.
    pub fn check_shortcuts(&self) {
        let taken = !self.shortcuts.all_work(&self.settings().borrow());
        match (taken, diag::health().problem(Problem::ShortcutTaken.of()).is_some()) {
            (true, false) => diag::failed(Problem::ShortcutTaken, 0),
            (false, true) => diag::works(Problem::ShortcutTaken),
            _ => {}
        }
    }

    pub fn weak(&self) -> Weak<App> {
        self.me.clone()
    }

    /// Shows the widget where it was last time.
    pub fn show(&self) -> Result<(), slint::PlatformError> {
        self.apply_look();
        self.refresh();
        self.settle(self.start_place());
        self.keep_floating();
        let (x, y) = self.body.window_spot(self.body.shape());
        self.body.ui.window().set_position(PhysicalPosition::new(x, y));
        self.body.ui.show()?;
        let me = self.me.clone();
        slint::spawn_local(async move {
            let Some(app) = me.upgrade() else { return };
            if app.body.ui.window().winit_window().await.is_ok() {
                if let Some(h) = window::handle(app.body.ui.window()) {
                    window::make_floating(h, false);
                    window::ignore_raw_input();
                }
                // The real scale is known only now.
                app.settle(app.start_place());
                app.keep_floating();
                app.place();
                app.start_snap();
                app.sync_away();
            }
        })
        .map_err(|e| slint::PlatformError::Other(e.to_string()))?;
        Ok(())
    }

    /// The saved place, or the top right of the main screen, at the size known so far.
    pub fn start_place(&self) -> Rect {
        let areas = window::work_areas();
        let main = areas.first().copied().unwrap_or(Rect::new(0, 0, 1280, 720));
        let size = self.shape_size();
        let s = self.settings().borrow();
        let wanted = match s.position {
            Some(p) => Rect::from_edge(p, size, s.fixed_edge),
            None => geometry::first_position(size, main, self.body.px(24.0)),
        };
        geometry::keep_visible(wanted, &areas)
    }

    // ---- What is shown ----

    pub fn view(&self) -> View {
        self.engine.borrow().view(clock::now())
    }

    /// Theme and shape.
    pub fn apply_look(&self) {
        self.show_look();
        self.dialogs.care.pause_screen.set_dark(self.is_dark());
        self.fill();
    }

    pub fn is_dark(&self) -> bool {
        theme::is_dark(self.settings().borrow().theme)
    }

    /// How the widget looks at the place where it is now.
    pub fn show_look(&self) {
        // On its way to another bar it keeps its look until it is out of sight.
        if self.snap.is_hopping() {
            return;
        }
        let (ui, quiet) = (&self.body.ui, self.is_quiet());
        ui.set_size(self.snap.size());
        ui.set_quiet(quiet);
        ui.set_disc(self.is_disc());
        ui.set_dark(self.snap.dark_bar().filter(|_| quiet).unwrap_or_else(|| self.is_dark()));
        ui.set_faint(!self.is_noticed() && self.is_faint());
        ui.set_still(self.full_screen_here());
    }

    /// It is used, or has something to say.
    fn is_noticed(&self) -> bool {
        let v = self.view();
        self.hovered.get() || self.is_dragging() || v.state == State::TimeUp || v.alerting
    }

    fn is_quiet(&self) -> bool {
        self.snap.is_seated() && !self.is_noticed()
    }

    fn is_disc(&self) -> bool {
        self.wants_disc() || self.snap.must_be_disc()
    }

    pub fn wants_disc(&self) -> bool {
        self.settings().borrow().shape == Shape::Disc
    }

    pub fn is_dragging(&self) -> bool {
        self.grip.is_moving()
    }

    pub fn show_away(&self, on: bool) {
        self.body.ui.set_away(on);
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
        let awake = clock::awake();
        if let Some(due) = self.due.replace(next.map(|wait| awake + wait)) {
            match awake.checked_sub(due) {
                Some(late) if late > MUCH_TOO_LATE => diag::failed(Problem::TimerLate, late.as_millis() as i64),
                Some(_) => diag::works(Problem::TimerLate),
                None => {}
            }
        }
        match next {
            // A little late is safer than a little early, which would need a second look.
            Some(wait) => {
                self.tick.start(TimerMode::SingleShot, wait + Duration::from_millis(1), self.callback(|a| a.refresh()));
            }
            None => self.tick.stop(),
        }
    }

    fn show_time(&self, v: &View) {
        self.body.show_time(v, self.mode() == Mode::Stopwatch);
        self.show_look();
        self.take_size();
        self.show_face();
    }

    /// The same widget in the settings window.
    pub fn show_face(&self) {
        let ui = &self.body.ui;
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
            let action = self.settings().borrow().clicks.table(self.engine.borrow().mode()).get(click, state);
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
        self.body.ui.set_action(icon);
        self.each_live(|l| l.set_action(icon));
    }

    // ---- Actions ----

    fn on_event(&self, event: Option<Event>) {
        match event {
            Some(Event::TimeUp | Event::Interval) => {
                self.silence();
                let s = self.settings().borrow();
                if let Some(file) = &s.alert_sound {
                    sound::play_for(file, &self.saved.own_sound(), self.engine.borrow().alert_length());
                }
                drop(s);
                if event == Some(Event::TimeUp) {
                    self.note_time_up();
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

    /// Five minutes, without changing the length that the user has set. A timer that is running goes on.
    pub fn start_break(&self) {
        if matches!(self.view().state, State::Running | State::Paused) {
            return self.show_message("Your current timer keeps running");
        }
        if self.mode() != Mode::Timer {
            self.set_mode(Mode::Timer);
        }
        let usual = self.settings().borrow().duration_secs;
        self.engine.borrow_mut().set_duration(BREAK_TIMER);
        self.act(Action::Start);
        self.engine.borrow_mut().set_duration(secs(usual));
        self.refresh();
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
                let changed = self.settings().borrow().clicks.table(mode).is_changed(click, col);
                self.refuse(no_action_message(click, changed, mode));
            }
        }
    }

    pub fn switch_shape(&self) {
        {
            let mut s = self.settings().borrow_mut();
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
        self.settings().borrow_mut().mode = m;
        self.refresh();
        self.fill();
        self.save();
    }

    pub fn set_duration(&self, n: u32) {
        self.settings().borrow_mut().duration_secs = n;
        self.engine.borrow_mut().set_duration(secs(n));
        self.refresh();
    }

    /// How often the stopwatch alerts.
    pub fn set_every(&self, n: u32) {
        self.settings().borrow_mut().stopwatch_every_secs = n;
        self.engine.borrow_mut().set_every(secs(n), clock::now());
        self.refresh();
    }

    pub fn alert_length(&self) -> Duration {
        self.engine.borrow().alert_length()
    }

    pub fn set_alert(&self, n: u8) {
        self.settings().borrow_mut().alert_secs = n;
        self.engine.borrow_mut().set_alert(secs(n));
        self.refresh();
    }

    pub fn news(&self, n: News) {
        match n {
            News::Hotkey(id) => {
                match self.shortcuts.command(id) {
                    Some(Command::StartPause) => self.start_or_pause(),
                    Some(Command::Stop) => self.act(Action::Stop),
                    Some(Command::Restart) => self.act(Action::Restart),
                    Some(Command::SwitchShape) => self.switch_shape(),
                    Some(Command::Follow) => self.toggle_follow(),
                    None => {}
                }
                self.show_for_a_moment();
            }
            News::TrayRightClick => self.open_settings(),
            News::Overdue => self.refresh(),
            News::OpenedAgain => match self.settings_in_view() {
                Some(h) => window::focus(h),
                None => {
                    self.show_for_a_moment();
                    self.body.ui.invoke_nudge();
                }
            },
            News::Key(k) => self.key_pressed(k),
            News::OwnSound(result) => self.take_own_sound(result),
            News::Usage(r) => self.usage_news(r),
            News::Noted(a) => self.noted(a),
            News::Failure => self.failure_news(),
            News::Ending => {
                let _ = self.saved.save_now();
                self.end_usage();
                toast::clear();
                diag::end();
            }
            News::KeysLost => self.stop_recording(),
            News::Surroundings => {
                self.check_usage_pause();
                self.fit_tray();
                self.apply_look();
                self.refresh();
                if self.snap.is_seated() {
                    self.refit();
                    self.follow_seat();
                } else if !self.is_dragging() {
                    self.settle(self.fitted());
                    self.place();
                }
            }
            News::Front(_) => self.front_changed(),
            News::Moved(id) => self.window_moved(id),
            News::Gone(id) => self.window_gone(id),
            News::Covered => self.dialogs.care.pause_screen.place(),
            News::Bar(found) => self.bar_found(found),
            News::QuietPlace { front, spot } => self.go_to_quiet_place(front, spot),
        }
    }

    pub fn is_hidden(&self) -> bool {
        self.hidden.get()
    }

    /// The widget makes way for the open settings window, and returns to its place afterwards.
    /// It also returns while that window is minimised, so that a running time is never out of sight.
    pub fn show_or_hide(&self) {
        let hide = self.settings_in_view().is_some() || self.is_tucked() || self.is_hidden_by_full_screen();
        let Some(h) = self.body.handle() else { return };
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
            self.show_look();
            self.take_size();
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
            self.key_check.start(TimerMode::Repeated, Duration::from_millis(50), self.callback(|a| {
                // Windows can miss the moment the mouse leaves, which would keep this check running.
                let mouse = window::cursor();
                if a.hovered.get() && !a.grip.is_pressed() && !a.body.shape().contains(mouse, a.body.px(4.0)) {
                    a.hovered.set(false);
                    // Slint must know as well, or it will not notice when the mouse comes back.
                    a.body.ui.window().dispatch_event(slint::platform::WindowEvent::PointerExited);
                    a.show_look();
                    a.take_size();
                }
                let settings = a.settings_in_view().and_then(window::bounds);
                if !settings.is_some_and(|s| s.contains(mouse, 0)) {
                    a.face_hovered.set(false);
                }
                a.show_icon(a.view().state);
                if !a.hovered.get() && !a.face_hovered.get() {
                    a.key_check.stop();
                }
            }));
        } else {
            self.key_check.stop();
        }
    }

    fn press(&self) {
        // In a quick movement the mouse is already elsewhere.
        self.grip.press(window::cursor_of_message(), self.body.shape());
    }

    fn drag(&self) {
        let far = (DRAG_START * self.body.scale()) as i32;
        match self.grip.pull(window::cursor(), window::button_held(), Instant::now(), far) {
            Pull::Nothing => {}
            Pull::Lost { moving } => {
                self.drag_check.stop();
                if moving {
                    self.end_move();
                }
            }
            Pull::Moved { start, by, picked_up } => {
                if picked_up {
                    self.lift();
                    // Some moves are never reported: those that end at the same point of the moving window.
                    self.drag_check.start(TimerMode::Repeated, Duration::from_millis(8), self.callback(|a| a.drag()));
                }
                self.carry(start, by);
            }
        }
    }

    /// Follows the mouse from where the widget was picked up.
    fn carry(&self, start: Rect, (dx, dy): (i32, i32)) {
        let r = self.with_size(start);
        let to = Rect { x: r.x + dx, y: r.y + dy, ..r };
        self.body.set_shape(geometry::keep_visible(to, &self.drag_areas()));
        self.update_outline();
        self.place();
        if !self.full_screen_here() {
            self.aim();
        }
    }

    fn release(&self) {
        if self.grip.is_moving() {
            self.drag_check.stop();
            self.drag();
        }
        match self.grip.release() {
            Some(Released::Move) => self.end_move(),
            Some(Released::Click) => self.click(),
            None => {}
        }
    }

    fn click(&self) {
        let click = self.held_click();
        let state = self.view().state;
        let action = self.settings().borrow().clicks.table(self.engine.borrow().mode()).get(click, state);
        self.run(action, click);
    }

    fn end_move(&self) {
        if self.full_screen_here() {
            self.settle(self.fitted());
        } else if !self.drop_in_bar() {
            self.settle(self.fitted());
            self.keep_floating();
        }
        self.show_look();
        self.take_size();
        self.place();
        self.moved_by_hand();
        self.save();
    }

    /// The taskbar can be a target, so the widget may move over it.
    fn drag_areas(&self) -> Vec<Rect> {
        let all = self.settings().borrow().snap.taskbar || self.full_screen_here();
        window::screens().into_iter().map(|s| if all { s.all } else { s.work }).collect()
    }

    /// This is where the widget floats, now and when no bar has room for it.
    fn keep_floating(&self) {
        let edge = self.body.anchor();
        self.remember_floating(self.body.shape().fixed_edge(edge), edge);
    }

    // ---- The small message ----

    fn refuse(&self, text: &str) {
        self.body.ui.invoke_nudge();
        self.nudges.set(self.nudges.get().wrapping_add(1));
        self.show_face();
        self.show_message(text);
    }

    pub fn show_message(&self, text: &str) {
        // Over a film or a game nothing may pop up.
        if self.full_screen_here() {
            return;
        }
        // Beside the widget, or near the bottom of the settings window while that hides the widget.
        let settings = self.settings_in_view().and_then(window::bounds);
        let beside = settings.map_or(self.body.shape(), |s| Rect::new(s.x, s.y + s.h - self.body.px(56.0), s.w, 0));
        self.message.show(text, self.is_dark(), beside, self.body.scale());
    }

    // ---- Position ----

    /// Size of the shape once any narrowing has finished.
    pub fn shape_size(&self) -> (i32, i32) {
        self.body.size_at(self.snap.size(), self.is_disc(), self.is_quiet())
    }

    /// The same place with today's size; the fixed edge and the middle stay put.
    fn with_size(&self, r: Rect) -> Rect {
        let new = geometry::resize(r, self.shape_size(), self.body.anchor());
        Rect { y: r.y + r.h / 2 - new.h / 2, ..new }
    }

    /// Today's size, moved only as far as needed to stay on screen.
    fn fitted(&self) -> Rect {
        geometry::fit(self.body.shape(), self.shape_size(), self.body.anchor(), &window::work_areas())
    }

    /// Follows a change of size.
    fn take_size(&self) {
        if self.snap.is_hopping() {
            return;
        }
        if self.snap.is_seated() {
            let size = (self.body.shape().w, self.body.shape().h);
            if size != self.shape_size() {
                self.refit();
                self.follow_seat();
            }
            return self.update_outline();
        }
        let same_edge = self.with_size(self.body.shape());
        if same_edge != self.body.shape() {
            let r = self.fitted();
            if r == same_edge {
                self.body.set_shape(r);
            } else if self.grip.is_pressed() {
                // The edge is chosen again when the drag ends.
                self.body.set_shape(r);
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

    /// Accepts a resting place and decides which edge stays fixed from now on.
    fn settle(&self, r: Rect) {
        self.put_shape(r, self.edge_for(r));
    }

    pub fn edge_for(&self, r: Rect) -> Anchor {
        geometry::nearest(r, &window::work_areas()).map_or(Anchor::Right, |a| geometry::anchor_for(r, a))
    }

    pub fn put_shape(&self, r: Rect, edge: Anchor) {
        self.body.put(r, edge);
        self.update_outline();
    }

    fn update_outline(&self) {
        self.body.update_outline(self.shape_size());
    }

    pub fn place(&self) {
        if self.snap.is_hopping() {
            return;
        }
        if let Some(h) = self.body.handle() {
            let (x, y) = self.snap.on_the_way(self.body.window_spot(self.body.shape()));
            window::move_to(h, x, y);
        }
    }

    // ---- Saving ----

    /// Saves shortly after the last change.
    pub fn save(&self) {
        self.saved.save();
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

    pub fn settings(&self) -> &RefCell<Settings> {
        self.saved.settings()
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
