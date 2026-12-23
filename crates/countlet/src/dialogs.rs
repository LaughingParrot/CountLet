//! The tray icon, the quick panel and the settings window. Each window exists only while it is open.

use crate::{
    app::App,
    care_page::CarePage,
    diag,
    help_page::HelpPage,
    lists::{at, put},
    parts::{self, shortcuts::Typed, sounds::Sounds},
    rings::Rings,
    rules_page::RulesPage,
    usage_page::UsagePage,
    win::{clock, dialog, startup, theme, window},
    ClickCell, ClickRow, Live, PanelWindow, SettingsWindow, Tray, WidgetState,
};
use countlet_core::{
    clicks::{Click, ClickAction, ClickSetup, ClickTable, Column, Keep},
    engine::{Action, Mode, State, View},
    health::Problem,
    geometry::{self, Rect},
    hotkey::Hotkey,
    settings::{duration_from_parts, Command, Shape, Theme, MAX_ALERT_SECS, OWN_SOUND},
    status::status,
};
use slint::{
    winit_030::{winit::event::WindowEvent, EventResult, WinitWindowAccessor},
    CloseRequestResponse, ComponentHandle, PhysicalPosition, Timer, TimerMode, VecModel,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};
use windows::Win32::Foundation::HWND;

const PANEL: (f32, f32) = (384.0, 466.0);
/// How much higher the panel is with the ring.
const RING: f32 = 190.0;
const REPORT_PAGE: i32 = 6;
const SETTINGS: (f32, f32) = (860.0, 690.0);
const UNDO_TIME: Duration = Duration::from_secs(5);
/// A tray click first takes the focus, which closes the panel. The same click must not reopen it.
const SAME_CLICK: Duration = Duration::from_millis(400);

/// Pages of the settings window that take care of themselves. A new one needs one more line here.
struct Page {
    connect: fn(&App, &Live<'_>),
    fill: fn(&App),
    /// The user has left the window with the page.
    leave: fn(&App),
}

const PAGES: [Page; 4] = [
    Page { connect: App::connect_usage, fill: App::fill_usage, leave: App::leave_usage },
    Page { connect: App::connect_rules, fill: App::fill_rules, leave: |_| {} },
    Page { connect: App::connect_care, fill: App::fill_care, leave: App::end_regular },
    Page { connect: App::connect_help, fill: App::fill_help, leave: |_| {} },
];

#[derive(Default)]
pub struct Dialogs {
    tray: RefCell<Option<Tray>>,
    panel: RefCell<Option<PanelWindow>>,
    settings: RefCell<Option<SettingsWindow>>,
    panel_closed: Cell<Option<Instant>>,
    sounds: Sounds,
    /// Hours, minutes and seconds exactly as typed, until the user leaves the boxes.
    typed: Cell<Option<(i32, i32, i32)>>,
    /// The mode to switch to once the user agrees to end the current run.
    asked_mode: Cell<Option<Mode>>,
    asked_keep: Cell<bool>,
    stopwatch_tab: Cell<bool>,
    undo: RefCell<Option<(ClickSetup, &'static str)>>,
    undo_end: Timer,
    click_rows: Rc<VecModel<ClickRow>>,
    click_cells: RefCell<Vec<Rc<VecModel<ClickCell>>>>,
    pub usage: UsagePage,
    pub rings: Rings,
    pub rules: RulesPage,
    pub help: HelpPage,
    pub care: CarePage,
}

fn mode_at(i: i32) -> Mode {
    if i == 1 {
        Mode::Stopwatch
    } else {
        Mode::Timer
    }
}

impl App {
    pub fn show_tray(&self) -> Result<(), slint::PlatformError> {
        let tray = Tray::new()?;
        tray.on_open(self.callback(|a| a.open_panel()));
        tray.on_quit(|| {
            let _ = slint::quit_event_loop();
        });
        tray.show()?;
        self.dialogs.tray.replace(Some(tray));
        self.fit_tray();
        // The icon's window may be made only after the first turn of the event loop.
        if !window::watch_tray() {
            Timer::single_shot(Duration::from_millis(500), || {
                if !window::watch_tray() {
                    diag::failed(Problem::TrayIcon, 0);
                }
            });
        }
        Ok(())
    }

    pub fn set_tip(&self, text: &str) {
        if let Some(t) = self.dialogs.tray.borrow().as_ref() {
            t.set_tip(text.into());
        }
    }

    /// Picks the icon drawn for the display scale of the main screen.
    pub fn fit_tray(&self) {
        if let Some(t) = self.dialogs.tray.borrow().as_ref() {
            t.set_size((window::main_scale() * 16.0).round() as i32);
        }
    }

    // ---- Opening and closing ----

    /// Opens the quick panel beside the tray, or closes it.
    pub fn open_panel(&self) {
        let d = &self.dialogs;
        if d.panel.borrow().is_some() {
            return self.close_panel();
        }
        if d.panel_closed.take().is_some_and(|t| t.elapsed() < SAME_CLICK) {
            return;
        }
        let Ok(p) = window::as_panel(PanelWindow::new) else { return };
        self.connect_live(&p.global::<Live>());
        p.on_dismiss(self.callback(|a| a.close_panel()));
        let lost = self.link(|a, ()| {
            let settings = a.dialogs.settings.borrow().as_ref().and_then(|s| window::handle(s.window()));
            if !window::ours_in_front() || settings.is_some_and(window::in_front) {
                a.dialogs.panel_closed.set(Some(Instant::now()));
                a.close_panel();
            }
        });
        let lost = Rc::new(lost);
        p.window().on_winit_window_event(move |_, e| {
            if matches!(e, WindowEvent::Focused(false)) {
                let lost = lost.clone();
                Timer::single_shot(Duration::ZERO, move || lost(()));
            }
            EventResult::Propagate
        });
        let (spot, ring) = self.panel_spot();
        p.set_ring(ring);
        parts::show(&p, (spot.x, spot.y), |_, h| window::focus(h));
        d.panel.replace(Some(p));
        self.fill();
    }

    /// Where the panel belongs, and whether it shows the ring.
    fn panel_spot(&self) -> (Rect, bool) {
        let area = window::work_areas().first().copied().unwrap_or(Rect::new(0, 0, 1280, 720));
        // The panel opens on the main screen, whose scale may differ from the widget's.
        let scale = window::main_scale();
        let px = |v: f32| (v * scale).round() as i32;
        let margin = px(12.0);
        // On a low screen the report is still in the settings window.
        let ring = self.settings().borrow().usage.on && px(PANEL.1 + RING) + margin <= area.h;
        let height = PANEL.1 + if ring { RING } else { 0.0 };
        (geometry::panel_spot((px(PANEL.0), px(height)), area, margin), ring)
    }

    /// Makes the panel higher or lower, with its lower edge in place.
    fn fit_panel(&self) {
        let panel = self.dialogs.panel.borrow();
        let Some(p) = panel.as_ref() else { return };
        let (spot, ring) = self.panel_spot();
        if p.get_ring() != ring {
            p.set_ring(ring);
            p.window().set_size(slint::PhysicalSize::new(spot.w as u32, spot.h as u32));
            p.window().set_position(PhysicalPosition::new(spot.x, spot.y));
        }
    }

    pub fn open_report(&self) {
        self.open_page(REPORT_PAGE);
    }

    pub fn with_settings(&self, f: impl FnOnce(&SettingsWindow)) {
        if let Some(s) = self.dialogs.settings.borrow().as_ref() {
            f(s);
        }
    }

    fn close_panel(&self) {
        if let Some(p) = self.dialogs.panel.take() {
            self.record(-1);
            let _ = p.hide();
            // The panel may be running the code that closes it.
            Timer::single_shot(Duration::ZERO, move || drop(p));
            self.end_questions();
        }
    }

    /// Opens the settings window, or brings the open one to the front.
    pub fn open_settings(&self) {
        let d = &self.dialogs;
        self.close_panel();
        if let Some(h) = d.settings.borrow().as_ref().and_then(|s| window::handle(s.window())) {
            return window::focus(h);
        }
        let Ok(s) = SettingsWindow::new() else { return };
        d.stopwatch_tab.set(self.mode() == Mode::Stopwatch);
        self.connect_live(&s.global::<Live>());
        self.hover_face(false);
        s.on_dismiss(self.callback(|a| a.close_settings()));
        let weak = s.as_weak();
        s.on_minimise(move || {
            if let Some(s) = weak.upgrade() {
                s.window().set_minimized(true);
            }
        });
        let f = self.link(|a, ()| a.close_settings());
        s.window().on_close_requested(move || {
            f(());
            CloseRequestResponse::HideWindow
        });
        let f = Rc::new(self.link(|a, ()| a.show_or_hide()));
        s.window().on_winit_window_event(move |_, e| {
            // Opening, minimising and restoring all bring one of these.
            if matches!(e, WindowEvent::Focused(_) | WindowEvent::Resized(_) | WindowEvent::Occluded(_)) {
                let f = f.clone();
                Timer::single_shot(Duration::ZERO, move || f(()));
            }
            EventResult::Propagate
        });
        let areas = window::work_areas();
        let area = geometry::nearest(self.body.shape(), &areas).unwrap_or(Rect::new(0, 0, 1280, 720));
        // On a low screen the window is shorter and its page scrolls.
        let margin = self.body.px(16.0);
        let size = (self.body.px(SETTINGS.0).min(area.w - margin), self.body.px(SETTINGS.1).min(area.h - margin));
        s.set_fixed_width(size.0 as f32 / self.body.scale());
        s.set_fixed_height(size.1 as f32 / self.body.scale());
        let spot = Rect::new(area.x + (area.w - size.0) / 2, area.y + (area.h - size.1) / 2, size.0, size.1);
        parts::show(&s, (spot.x, spot.y), |_, h| {
            dialog::attach(h);
            window::focus(h);
        });
        d.settings.replace(Some(s));
        self.fill();
    }

    fn close_settings(&self) {
        if let Some(s) = self.dialogs.settings.take() {
            self.record(-1);
            self.hover_face(false);
            let _ = s.hide();
            Timer::single_shot(Duration::ZERO, move || drop(s));
            self.end_report();
            self.end_questions();
            self.show_or_hide();
        }
    }

    /// The settings window, unless it is closed or minimised.
    pub fn settings_in_view(&self) -> Option<HWND> {
        let s = self.dialogs.settings.borrow();
        window::handle(s.as_ref()?.window()).filter(|h| window::is_open(*h))
    }

    fn end_questions(&self) {
        let d = &self.dialogs;
        d.typed.set(None);
        d.asked_mode.set(None);
        d.asked_keep.set(false);
        PAGES.iter().for_each(|p| (p.leave)(self));
        d.undo.take();
        d.undo_end.stop();
        self.end_preview();
        self.fill();
    }

    // ---- Alert sounds ----

    fn list_sounds(&self) {
        let own = self.settings().borrow().own_sound.clone();
        self.dialogs.sounds.list(own);
    }

    fn choose_own_sound(&self) {
        let Some(owner) = self.settings_in_view().filter(|_| !self.dialogs.sounds.is_choosing()) else { return };
        // The copy may be playing, and could not be replaced then.
        self.silence();
        self.dialogs.sounds.choose_own(owner, self.saved.own_sound());
    }

    pub fn take_own_sound(&self, result: Result<Option<String>, &'static str>) {
        self.dialogs.sounds.chosen();
        match result {
            Ok(None) => {}
            Ok(Some(name)) => {
                {
                    let mut s = self.settings().borrow_mut();
                    s.own_sound = Some(name);
                    s.alert_sound = Some(OWN_SOUND.into());
                }
                self.list_sounds();
                let names = self.dialogs.sounds.names();
                self.each_live(|l| l.set_sounds(names.clone()));
                self.changed();
            }
            Err(why) => self.show_message(why),
        }
    }

    /// Plays the chosen sound as long as the alert would, or stops it.
    fn preview(&self) {
        let sounds = &self.dialogs.sounds;
        if sounds.is_previewing() {
            return self.end_preview();
        }
        let s = self.settings().borrow();
        let Some(file) = &s.alert_sound else { return };
        sounds.preview(file, &self.saved.own_sound(), self.alert_length(), self.callback(|a| a.end_preview()));
        self.show_preview();
    }

    /// A real alert that is sounding goes on.
    pub fn end_preview(&self) {
        if self.dialogs.sounds.is_previewing() {
            self.silence();
        }
    }

    /// Stops the alert and any preview.
    pub fn silence(&self) {
        self.dialogs.sounds.silence();
        self.show_preview();
    }

    fn show_preview(&self) {
        let on = self.dialogs.sounds.is_previewing();
        self.each_live(|l| l.set_previewing(on));
    }

    // ---- What the windows show ----

    pub fn each_live(&self, f: impl Fn(&Live)) {
        if let Some(p) = self.dialogs.panel.borrow().as_ref() {
            f(&p.global::<Live>());
        }
        if let Some(s) = self.dialogs.settings.borrow().as_ref() {
            f(&s.global::<Live>());
        }
    }

    fn any_open(&self) -> bool {
        let d = &self.dialogs;
        d.panel.borrow().is_some() || d.settings.borrow().is_some()
    }

    /// The live status. Runs each time the widget changes.
    pub fn fill_status(&self, v: &View) {
        if !self.any_open() {
            return;
        }
        let s = status(v, self.mode(), self.run_secs(), clock::secs_of_day());
        self.each_live(|l| {
            l.set_title(s.title.as_str().into());
            l.set_detail(s.detail.as_str().into());
            l.set_short_detail(s.short_detail.as_str().into());
            l.set_fraction((v.fraction * 720.0).round() / 720.0);
            l.set_state(WidgetState::from(v.state));
        });
    }

    /// Everything the windows show.
    pub fn fill(&self) {
        if !self.any_open() {
            return;
        }
        let d = &self.dialogs;
        self.fit_panel();
        self.fill_status(&self.view());
        self.show_face();
        self.fill_clicks();
        let s = self.settings().borrow();
        let dark = theme::is_dark(s.theme);
        if let Some(p) = d.panel.borrow().as_ref() {
            p.set_dark(dark);
        }
        if let Some(w) = d.settings.borrow().as_ref() {
            w.set_dark(dark);
        }
        let stopwatch = self.mode() == Mode::Stopwatch;
        let secs = if stopwatch { s.stopwatch_every_secs } else { s.duration_secs } as i32;
        let (hr, min, sec) = d.typed.get().unwrap_or((secs / 3600, secs / 60 % 60, secs % 60));
        let sound = d.sounds.place_of(s.alert_sound.as_deref());
        let startup = startup::is_on();
        self.shortcuts.fill(&s);
        PAGES.iter().for_each(|p| (p.fill)(self));
        self.each_live(|l| {
            l.set_stopwatch(stopwatch);
            l.set_hours(hr);
            l.set_minutes(min);
            l.set_seconds(sec);
            l.set_shape(i32::from(s.shape == Shape::Disc));
            l.set_theme(s.theme as i32);
            l.set_sound(sound);
            l.set_alert_secs(s.alert_secs.into());
            l.set_startup(startup);
            l.set_recording(self.shortcuts.recording().map_or(-1, |c| c as i32));
            l.set_per_mode(s.clicks.per_mode);
            l.set_click_tab(d.stopwatch_tab.get().into());
            l.set_ask_mode(d.asked_mode.get().is_some());
            l.set_ask_keep(d.asked_keep.get());
            l.set_snap_title(s.snap.title_bar);
            l.set_follow(s.snap.follow);
            l.set_snap_taskbar(s.snap.taskbar);
            l.set_move_away(s.away.on);
            l.set_when_floating(s.away.floating as i32);
            l.set_when_full(s.away.full as i32);
            l.set_undo_text(d.undo.borrow().as_ref().map_or("", |u| u.1).into());
        });
    }

    fn fill_clicks(&self) {
        let (s, d) = (self.settings().borrow(), &self.dialogs);
        let table = s.clicks.table(self.tab_mode());
        let mut cells = d.click_cells.borrow_mut();
        cells.resize_with(Click::ALL.len(), Rc::default);
        for (i, click) in Click::ALL.into_iter().enumerate() {
            for (j, col) in Column::ALL.into_iter().enumerate() {
                let action = table.cell(click, col) as i32;
                put(&cells[i], j, ClickCell { action, is_changed: table.is_changed(click, col) });
            }
            let is_changed = Column::ALL.iter().any(|c| table.is_changed(click, *c));
            // The longest name takes two lines.
            let name = if click == Click::CtrlShift { "Ctrl + Shift\n+ Click" } else { click.name() };
            put(&d.click_rows, i, ClickRow { name: name.into(), cells: cells[i].clone().into(), is_changed });
        }
    }

    fn tab_mode(&self) -> Mode {
        mode_at(self.dialogs.stopwatch_tab.get().into())
    }

    // ---- What the user changes ----

    fn connect_live(&self, l: &Live<'_>) {
        self.list_sounds();
        l.set_sounds(self.dialogs.sounds.names());
        l.set_shortcuts(self.shortcuts.rows());
        l.set_clicks(self.dialogs.click_rows.clone().into());
        self.connect_timer(l);
        self.connect_general(l);
        self.connect_clicks(l);
        self.connect_places(l);
        PAGES.iter().for_each(|p| (p.connect)(self, l));
    }

    fn connect_timer(&self, l: &Live<'_>) {
        l.on_toggle_run(self.callback(|a| a.start_or_pause()));
        l.on_restart(self.callback(|a| a.act(Action::Restart)));
        l.on_stop(self.callback(|a| a.act(Action::Stop)));
        l.on_choose_mode(self.link(|a, i| a.choose_mode(mode_at(i))));
        l.on_answer_mode(self.link(|a, yes| {
            if let (Some(m), true) = (a.dialogs.asked_mode.take(), yes) {
                a.set_mode(m);
            }
            a.fill();
        }));
        let f = self.link(|a, (h, m, s)| a.type_duration(h, m, s));
        l.on_type_duration(move |h, m, s| f((h, m, s)));
        l.on_end_duration(self.callback(|a| {
            a.dialogs.typed.set(None);
            a.fill();
        }));
        l.on_face_clicked(self.callback(|a| a.click_face()));
        l.on_face_hovered(self.link(App::hover_face));
    }

    fn connect_general(&self, l: &Live<'_>) {
        l.on_choose_shape(self.link(|a, i| {
            if (a.settings().borrow().shape as i32) != i {
                a.switch_shape();
            }
        }));
        l.on_choose_theme(self.link(|a, i: i32| {
            a.settings().borrow_mut().theme = [Theme::System, Theme::Light, Theme::Dark][i.clamp(0, 2) as usize];
            a.apply_look();
            a.save();
        }));
        l.on_choose_sound(self.link(|a, i: i32| {
            a.end_preview();
            a.settings().borrow_mut().alert_sound = a.dialogs.sounds.file_at(i);
            a.changed();
        }));
        l.on_preview_sound(self.callback(|a| a.preview()));
        l.on_own_sound(self.callback(|a| a.choose_own_sound()));
        l.on_set_alert(self.link(|a, n: i32| {
            a.set_alert(n.clamp(1, MAX_ALERT_SECS.into()) as u8);
            a.changed();
        }));
        l.on_set_startup(self.link(|a, on| {
            let done = startup::set(on).map_err(std::io::Error::from);
            let failed = diag::check(Problem::StartupSet, done).is_none();
            a.fill();
            if failed {
                a.show_message("Windows didn't allow this change");
            }
        }));
        l.on_open_settings(self.callback(|a| a.open_settings()));
        l.on_quit(|| {
            let _ = slint::quit_event_loop();
        });
    }

    /// Shortcuts, and what each click does.
    fn connect_clicks(&self, l: &Live<'_>) {
        l.on_record(self.link(App::record));
        let f = self.link(|a, (r, c, action): (i32, i32, i32)| {
            let choice = (at(&Click::ALL, r), at(&Column::ALL, c), at(&ClickAction::ALL, action));
            let (Some(click), Some(col), Some(action)) = choice else { return };
            let mode = a.tab_mode();
            a.settings().borrow_mut().clicks.table_mut(mode).set(click, col, action);
            a.dialogs.undo.take();
            a.changed();
        });
        l.on_choose_click(move |r, c, action| f((r, c, action)));
        l.on_reset_row(self.link(|a, r: i32| {
            let Some(click) = at(&Click::ALL, r) else { return };
            let mode = a.tab_mode();
            a.reset("Actions reset", |s| s.table_mut(mode).reset_row(click));
        }));
        l.on_reset_clicks(self.link(|a, both| a.reset_clicks(both == 1)));
        l.on_choose_per_mode(self.link(App::choose_per_mode));
        l.on_choose_tab(self.link(|a, i| {
            a.dialogs.stopwatch_tab.set(i == 1);
            a.fill();
        }));
        l.on_answer_keep(self.link(|a, i| {
            a.dialogs.asked_keep.set(false);
            if i > 0 {
                a.dialogs.undo.take();
                a.settings().borrow_mut().clicks.use_all_modes(if i == 1 { Keep::Timer } else { Keep::Stopwatch });
            }
            a.changed();
        }));
        l.on_undo(self.callback(|a| {
            if let Some((before, _)) = a.dialogs.undo.take() {
                a.settings().borrow_mut().clicks = before;
            }
            a.changed();
        }));
    }

    fn connect_places(&self, l: &Live<'_>) {
        l.on_set_snap_title(self.link(App::set_snap_title_bar));
        l.on_set_follow(self.link(App::set_follow));
        l.on_set_snap_taskbar(self.link(App::set_snap_taskbar));
        l.on_set_move_away(self.link(App::set_move_away));
        l.on_set_when_floating(self.link(App::set_when_floating));
        l.on_set_when_full(self.link(App::set_when_full));
    }

    pub fn changed(&self) {
        self.fill();
        self.save();
    }

    fn choose_mode(&self, m: Mode) {
        if m == self.mode() {
            return;
        }
        if matches!(self.view().state, State::Running | State::Paused) {
            self.dialogs.asked_mode.set(Some(m));
            self.fill();
        } else {
            self.set_mode(m);
        }
    }

    fn type_duration(&self, h: i32, m: i32, s: i32) {
        self.dialogs.typed.set(Some((h, m, s)));
        let part = |n: i32| n.max(0) as u32;
        let secs = duration_from_parts(part(h), part(m), part(s));
        if self.mode() == Mode::Stopwatch {
            self.set_every(secs);
        } else {
            self.set_duration(secs);
        }
        self.changed();
    }

    // ---- Shortcuts ----

    /// Starts recording a shortcut for this row, or stops with -1.
    fn record(&self, row: i32) {
        self.shortcuts.record(at(&Command::ALL, row));
        self.fill();
    }

    pub fn stop_recording(&self) {
        if self.shortcuts.recording().is_some() {
            self.record(-1);
        }
    }

    pub fn key_pressed(&self, k: Hotkey) {
        match self.shortcuts.type_key(k, self.settings()) {
            Typed::Nothing => {}
            Typed::Ended => self.fill(),
            Typed::Changed => {
                self.check_shortcuts();
                self.changed();
            }
        }
    }

    // ---- Click actions ----

    fn choose_per_mode(&self, on: bool) {
        self.dialogs.undo.take();
        {
            let mut s = self.settings().borrow_mut();
            if on && !s.clicks.per_mode {
                s.clicks.use_per_mode();
            } else if !on && s.clicks.needs_choice() {
                self.dialogs.asked_keep.set(true);
            } else if !on && s.clicks.per_mode {
                s.clicks.use_all_modes(Keep::Timer);
            }
        }
        self.changed();
    }

    fn reset_clicks(&self, both: bool) {
        let mode = self.tab_mode();
        let per_mode = self.settings().borrow().clicks.per_mode;
        let text = match (per_mode, both, mode) {
            (false, ..) => "Defaults restored",
            (_, true, _) => "Both profiles reset",
            (_, _, Mode::Timer) => "Timer reset",
            (_, _, Mode::Stopwatch) => "Stopwatch reset",
        };
        self.reset(text, |s| {
            *s.table_mut(mode) = ClickTable::default();
            if both {
                *s.table_mut(Mode::Timer) = ClickTable::default();
                *s.table_mut(Mode::Stopwatch) = ClickTable::default();
            }
        });
    }

    /// Changes the click setup and offers Undo for a few seconds.
    fn reset(&self, text: &'static str, change: impl FnOnce(&mut ClickSetup)) {
        let d = &self.dialogs;
        {
            let mut s = self.settings().borrow_mut();
            d.undo.replace(Some((s.clicks, text)));
            change(&mut s.clicks);
        }
        d.undo_end.start(TimerMode::SingleShot, UNDO_TIME, self.callback(|a| {
            a.dialogs.undo.take();
            a.fill();
        }));
        self.changed();
    }
}
