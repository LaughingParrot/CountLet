//! The tray icon, the quick panel and the settings window. Each window exists only while it is open.

use crate::{
    app::App,
    win::{clock, dialog, own_sound, sound, startup, theme, window},
    ClickCell, ClickRow, Live, PanelWindow, SettingsWindow, ShortcutRow, Tray, TrayMenu, WidgetState,
};
use countlet_core::{
    clicks::{Click, ClickAction, ClickSetup, ClickTable, Column, Keep},
    engine::{Action, Mode, State, View},
    geometry::{self, Rect},
    hotkey::Hotkey,
    settings::{duration_from_parts, Command, Recorded, Shape, Theme, MAX_ALERT_SECS, OWN_SOUND},
    status::status,
};
use slint::{
    winit_030::{winit::event::WindowEvent, EventResult, WinitWindowAccessor},
    CloseRequestResponse, ComponentHandle, Model, ModelRc, PhysicalPosition, SharedString, Timer, TimerMode, VecModel,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};
use windows::Win32::Foundation::HWND;

const PANEL: (f32, f32) = (384.0, 366.0);
const MENU: (f32, f32) = (276.0, 418.0);
const SETTINGS: (f32, f32) = (860.0, 690.0);
const UNDO_TIME: Duration = Duration::from_secs(5);
/// A tray click first takes the focus, which closes the panel. The same click must not reopen it.
const SAME_CLICK: Duration = Duration::from_millis(400);

#[derive(Default)]
pub struct Dialogs {
    tray: RefCell<Option<Tray>>,
    panel: RefCell<Option<PanelWindow>>,
    settings: RefCell<Option<SettingsWindow>>,
    menu: RefCell<Option<TrayMenu>>,
    panel_closed: Cell<Option<Instant>>,
    sounds: RefCell<Vec<(String, String)>>,
    /// Hours, minutes and seconds exactly as typed, until the user leaves the boxes.
    typed: Cell<Option<(i32, i32, i32)>>,
    /// The mode to switch to once the user agrees to end the current run.
    asked_mode: Cell<Option<Mode>>,
    asked_keep: Cell<bool>,
    stopwatch_tab: Cell<bool>,
    recording: Cell<Option<Command>>,
    refused: RefCell<Option<(Command, String)>>,
    undo: RefCell<Option<(ClickSetup, &'static str)>>,
    undo_end: Timer,
    previewing: Cell<bool>,
    preview_end: Timer,
    /// The window for choosing a sound file is open, or its file is being read.
    choosing: Cell<bool>,
    shortcut_rows: Rc<VecModel<ShortcutRow>>,
    click_rows: Rc<VecModel<ClickRow>>,
    click_cells: RefCell<Vec<Rc<VecModel<ClickCell>>>>,
}

fn mode_at(i: i32) -> Mode {
    if i == 1 {
        Mode::Stopwatch
    } else {
        Mode::Timer
    }
}

/// The entry at a position that came from the interface.
fn at<T: Copy>(all: &[T], i: i32) -> Option<T> {
    all.get(usize::try_from(i).ok()?).copied()
}

/// Changes only what differs, so open lists and the keyboard focus stay where they are.
fn put<T: Clone + PartialEq + 'static>(model: &VecModel<T>, i: usize, value: T) {
    match model.row_data(i) {
        None => model.push(value),
        Some(old) if old != value => model.set_row_data(i, value),
        _ => {}
    }
}

impl App {
    pub fn show_tray(&self) -> Result<(), slint::PlatformError> {
        let tray = Tray::new()?;
        let f = self.link(|a, ()| a.open_panel());
        tray.on_open(move || f(()));
        tray.on_quit(|| {
            let _ = slint::quit_event_loop();
        });
        tray.show()?;
        self.dialogs.tray.replace(Some(tray));
        // The icon's window may be made only after the first turn of the event loop.
        if !window::watch_tray() {
            Timer::single_shot(Duration::from_millis(500), || {
                window::watch_tray();
            });
        }
        Ok(())
    }

    /// The menu of the tray icon, at the mouse.
    pub fn open_menu(&self) {
        self.close_menu();
        self.close_panel();
        let Ok(m) = window::as_panel(TrayMenu::new) else { return };
        self.connect_live(&m.global::<Live>());
        let f = self.link(|a, ()| a.close_menu());
        m.on_dismiss(move || f(()));
        let lost = Rc::new(self.link(|a, ()| {
            let menu = a.dialogs.menu.borrow().as_ref().and_then(|m| window::handle(m.window()));
            if !menu.is_some_and(window::in_front) {
                a.close_menu();
            }
        }));
        m.window().on_winit_window_event(move |_, e| {
            if matches!(e, WindowEvent::Focused(false)) {
                let lost = lost.clone();
                Timer::single_shot(Duration::ZERO, move || lost(()));
            }
            EventResult::Propagate
        });
        let mouse = window::cursor();
        let scale = window::scale_at(mouse);
        let size = ((MENU.0 * scale).round() as i32, (MENU.1 * scale).round() as i32);
        let areas = window::work_areas();
        let area = geometry::nearest(Rect::new(mouse.0, mouse.1, 0, 0), &areas).unwrap_or(Rect::new(0, 0, 1280, 720));
        self.present(&m, geometry::menu_spot(mouse, size, area), |_| {});
        self.dialogs.menu.replace(Some(m));
        self.fill();
    }

    fn close_menu(&self) {
        if let Some(m) = self.dialogs.menu.take() {
            let _ = m.hide();
            // The menu may be running the code that closes it.
            Timer::single_shot(Duration::ZERO, move || drop(m));
        }
    }

    // ---- Opening and closing ----

    /// Opens the quick panel beside the tray, or closes it.
    pub fn open_panel(&self) {
        let d = &self.dialogs;
        self.close_menu();
        if d.panel.borrow().is_some() {
            return self.close_panel();
        }
        if d.panel_closed.take().is_some_and(|t| t.elapsed() < SAME_CLICK) {
            return;
        }
        let Ok(p) = window::as_panel(PanelWindow::new) else { return };
        self.connect_live(&p.global::<Live>());
        let f = self.link(|a, ()| a.close_panel());
        p.on_dismiss(move || f(()));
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
        let area = window::work_areas().first().copied().unwrap_or(Rect::new(0, 0, 1280, 720));
        // The panel opens on the main screen, whose scale may differ from the widget's.
        let scale = window::main_scale();
        let px = |v: f32| (v * scale).round() as i32;
        let spot = geometry::panel_spot((px(PANEL.0), px(PANEL.1)), area, px(12.0));
        self.present(&p, spot, |_| {});
        d.panel.replace(Some(p));
        self.fill();
    }

    fn close_panel(&self) {
        if let Some(p) = self.dialogs.panel.take() {
            let _ = p.hide();
            // The panel may be running the code that closes it.
            Timer::single_shot(Duration::ZERO, move || drop(p));
            self.end_questions();
        }
    }

    /// Opens the settings window, or brings the open one to the front.
    pub fn open_settings(&self) {
        let d = &self.dialogs;
        self.close_menu();
        self.close_panel();
        if let Some(h) = d.settings.borrow().as_ref().and_then(|s| window::handle(s.window())) {
            return window::focus(h);
        }
        let Ok(s) = SettingsWindow::new() else { return };
        d.stopwatch_tab.set(self.mode() == Mode::Stopwatch);
        self.connect_live(&s.global::<Live>());
        self.hover_face(false);
        let f = self.link(|a, ()| a.close_settings());
        s.on_dismiss(move || f(()));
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
        let area = geometry::nearest(self.shape(), &areas).unwrap_or(Rect::new(0, 0, 1280, 720));
        // On a low screen the window is shorter and its page scrolls.
        let margin = self.px(16.0);
        let size = (self.px(SETTINGS.0).min(area.w - margin), self.px(SETTINGS.1).min(area.h - margin));
        s.set_fixed_width(size.0 as f32 / self.scale());
        s.set_fixed_height(size.1 as f32 / self.scale());
        let spot = Rect::new(area.x + (area.w - size.0) / 2, area.y + (area.h - size.1) / 2, size.0, size.1);
        self.present(&s, spot, dialog::attach);
        d.settings.replace(Some(s));
        self.fill();
    }

    fn close_settings(&self) {
        if let Some(s) = self.dialogs.settings.take() {
            self.record(-1);
            self.hover_face(false);
            let _ = s.hide();
            Timer::single_shot(Duration::ZERO, move || drop(s));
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
        d.undo.take();
        d.undo_end.stop();
        self.end_preview();
        self.fill();
    }

    // ---- Alert sounds ----

    /// The user's own sound first, if there is one, then those of Windows.
    fn list_sounds(&self) {
        let own = self.settings().borrow().own_sound.clone().map(|name| (OWN_SOUND.to_string(), name));
        *self.dialogs.sounds.borrow_mut() = own.into_iter().chain(sound::list()).collect();
    }

    fn sound_names(&self) -> ModelRc<SharedString> {
        let sounds = self.dialogs.sounds.borrow();
        let names = std::iter::once("None".into()).chain(sounds.iter().map(|(_, n)| n.into()));
        ModelRc::new(VecModel::from(names.collect::<Vec<SharedString>>()))
    }

    fn choose_own_sound(&self) {
        let d = &self.dialogs;
        let Some(owner) = self.settings_in_view() else { return };
        if d.choosing.get() {
            return;
        }
        // The copy may be playing, and could not be replaced then.
        self.silence();
        d.choosing.set(own_sound::choose(owner, self.own_sound()));
    }

    pub fn take_own_sound(&self, result: Result<Option<String>, &'static str>) {
        self.dialogs.choosing.set(false);
        match result {
            Ok(None) => {}
            Ok(Some(name)) => {
                {
                    let mut s = self.settings().borrow_mut();
                    s.own_sound = Some(name);
                    s.alert_sound = Some(OWN_SOUND.into());
                }
                self.list_sounds();
                let names = self.sound_names();
                self.each_live(|l| l.set_sounds(names.clone()));
                self.changed();
            }
            Err(why) => self.show_message(why),
        }
    }

    /// Plays the chosen sound as long as the alert would, or stops it.
    fn preview(&self) {
        let d = &self.dialogs;
        if d.previewing.get() {
            return self.end_preview();
        }
        let s = self.settings().borrow();
        let Some(file) = &s.alert_sound else { return };
        let length = self.alert_length();
        sound::play_for(file, &self.own_sound(), length);
        let f = self.link(|a, ()| a.end_preview());
        d.preview_end.start(TimerMode::SingleShot, length, move || f(()));
        self.show_preview(true);
    }

    /// A real alert that is sounding goes on.
    pub fn end_preview(&self) {
        if self.dialogs.previewing.get() {
            self.silence();
        }
    }

    /// Stops the alert and any preview.
    pub fn silence(&self) {
        sound::stop();
        self.dialogs.preview_end.stop();
        self.show_preview(false);
    }

    fn show_preview(&self, on: bool) {
        self.dialogs.previewing.set(on);
        self.each_live(|l| l.set_previewing(on));
    }

    /// Shows a window at a place and gives it the keyboard.
    fn present<W: ComponentHandle + 'static>(&self, w: &W, spot: Rect, ready: fn(HWND)) {
        w.window().set_position(PhysicalPosition::new(spot.x, spot.y));
        if w.show().is_err() {
            return;
        }
        let weak = w.as_weak();
        let _ = slint::spawn_local(async move {
            // The native window exists only after the first turn of the event loop.
            let Some(w) = weak.upgrade() else { return };
            if w.window().winit_window().await.is_ok() {
                if let Some(h) = window::handle(w.window()) {
                    ready(h);
                    window::focus(h);
                }
            }
        });
    }

    // ---- What the windows show ----

    pub fn each_live(&self, f: impl Fn(&Live)) {
        if let Some(p) = self.dialogs.panel.borrow().as_ref() {
            f(&p.global::<Live>());
        }
        if let Some(s) = self.dialogs.settings.borrow().as_ref() {
            f(&s.global::<Live>());
        }
        if let Some(m) = self.dialogs.menu.borrow().as_ref() {
            f(&m.global::<Live>());
        }
    }

    fn any_open(&self) -> bool {
        let d = &self.dialogs;
        d.panel.borrow().is_some() || d.settings.borrow().is_some() || d.menu.borrow().is_some()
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
        self.fill_status(&self.view());
        self.show_face();
        self.fill_shortcuts();
        self.fill_clicks();
        let s = self.settings().borrow();
        let dark = theme::is_dark(s.theme);
        if let Some(p) = d.panel.borrow().as_ref() {
            p.set_dark(dark);
        }
        if let Some(w) = d.settings.borrow().as_ref() {
            w.set_dark(dark);
        }
        if let Some(m) = d.menu.borrow().as_ref() {
            m.set_dark(dark);
        }
        let stopwatch = self.mode() == Mode::Stopwatch;
        let secs = if stopwatch { s.stopwatch_every_secs } else { s.duration_secs } as i32;
        let (hr, min, sec) = d.typed.get().unwrap_or((secs / 3600, secs / 60 % 60, secs % 60));
        let sound = match &s.alert_sound {
            None => 0,
            Some(f) => d.sounds.borrow().iter().position(|(n, _)| n == f).map_or(-1, |i| i as i32 + 1),
        };
        let startup = startup::is_on();
        let keys = |c: Command| -> SharedString {
            let key = s.shortcuts.get(&c).copied().flatten().filter(|_| self.hotkeys().borrow().is_active(c));
            key.map(|k| k.labels().join("+")).unwrap_or_default().into()
        };
        let (run, restart, stop) = (keys(Command::StartPause), keys(Command::Restart), keys(Command::Stop));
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
            l.set_run_keys(run.clone());
            l.set_restart_keys(restart.clone());
            l.set_stop_keys(stop.clone());
            l.set_recording(d.recording.get().map_or(-1, |c| c as i32));
            l.set_per_mode(s.clicks.per_mode);
            l.set_click_tab(d.stopwatch_tab.get().into());
            l.set_ask_mode(d.asked_mode.get().is_some());
            l.set_ask_keep(d.asked_keep.get());
            l.set_undo_text(d.undo.borrow().as_ref().map_or("", |u| u.1).into());
        });
    }

    fn fill_shortcuts(&self) {
        let (s, d) = (self.settings().borrow(), &self.dialogs);
        for (i, c) in Command::ALL.into_iter().enumerate() {
            let key = s.shortcuts.get(&c).copied().flatten();
            let warning = match d.refused.borrow().as_ref() {
                Some((which, text)) if *which == c => text.clone(),
                _ if key.is_some() && !self.hotkeys().borrow().is_active(c) => "Used by another app".into(),
                _ => String::new(),
            };
            let keys: Vec<SharedString> =
                key.map(|k| k.labels()).unwrap_or_default().into_iter().map(Into::into).collect();
            let row = ShortcutRow {
                name: c.name().into(),
                detail: c.detail().into(),
                keys: ModelRc::new(VecModel::from(keys)),
                warning: warning.into(),
            };
            put(&d.shortcut_rows, i, row);
        }
    }

    fn fill_clicks(&self) {
        const NAMES: [&str; 4] = ["Click", "Shift + click", "Ctrl + click", "Ctrl + Shift\n+ click"];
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
            put(&d.click_rows, i, ClickRow { name: NAMES[i].into(), cells: cells[i].clone().into(), is_changed });
        }
    }

    fn tab_mode(&self) -> Mode {
        mode_at(self.dialogs.stopwatch_tab.get().into())
    }

    // ---- What the user changes ----

    fn connect_live(&self, l: &Live<'_>) {
        self.list_sounds();
        l.set_sounds(self.sound_names());
        l.set_shortcuts(self.dialogs.shortcut_rows.clone().into());
        l.set_clicks(self.dialogs.click_rows.clone().into());

        let f = self.link(|a, ()| a.start_or_pause());
        l.on_toggle_run(move || f(()));
        let f = self.link(|a, ()| a.act(Action::Restart));
        l.on_restart(move || f(()));
        let f = self.link(|a, ()| a.act(Action::Stop));
        l.on_stop(move || f(()));
        l.on_choose_mode(self.link(|a, i| a.choose_mode(mode_at(i))));
        l.on_answer_mode(self.link(|a, yes| {
            if let (Some(m), true) = (a.dialogs.asked_mode.take(), yes) {
                a.set_mode(m);
            }
            a.fill();
        }));
        l.on_quick_time(self.link(|a, minutes: i32| {
            let secs = duration_from_parts(0, minutes.max(0) as u32, 0);
            a.dialogs.typed.set(None);
            if a.mode() == Mode::Stopwatch {
                a.set_every(secs);
            } else if !matches!(a.view().state, State::Running | State::Paused) {
                a.set_duration(secs);
                a.act(Action::Restart);
            }
            a.changed();
        }));
        let f = self.link(|a, (h, m, s)| a.type_duration(h, m, s));
        l.on_type_duration(move |h, m, s| f((h, m, s)));
        let f = self.link(|a, ()| {
            a.dialogs.typed.set(None);
            a.fill();
        });
        l.on_end_duration(move || f(()));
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
            let file = a.dialogs.sounds.borrow().get((i - 1).max(0) as usize).map(|(f, _)| f.clone());
            a.settings().borrow_mut().alert_sound = if i > 0 { file } else { None };
            a.changed();
        }));
        let f = self.link(|a, ()| a.preview());
        l.on_preview_sound(move || f(()));
        let f = self.link(|a, ()| a.choose_own_sound());
        l.on_own_sound(move || f(()));
        let f = self.link(|a, ()| a.click_face());
        l.on_face_clicked(move || f(()));
        l.on_face_hovered(self.link(App::hover_face));
        l.on_set_alert(self.link(|a, n: i32| {
            a.set_alert(n.clamp(1, MAX_ALERT_SECS.into()) as u8);
            a.changed();
        }));
        l.on_set_startup(self.link(|a, on| {
            let failed = startup::set(on).is_err();
            a.fill();
            if failed {
                a.show_message("Windows did not allow this change");
            }
        }));
        let f = self.link(|a, ()| a.open_settings());
        l.on_open_settings(move || f(()));
        l.on_quit(|| {
            let _ = slint::quit_event_loop();
        });

        l.on_record(self.link(App::record));
        let f = self.link(|a, (r, c, action): (i32, i32, i32)| {
            let choice = (at(&Click::ALL, r), at(&Column::ALL, c), at(&ClickAction::ALL, action));
            let (Some(click), Some(col), Some(action)) = choice else { return };
            let mode = a.tab_mode();
            a.settings().borrow_mut().clicks.table_mut(mode).set(click, col, action);
            a.dialogs.undo.take();
        });
        let done = self.link(|a, ()| a.changed());
        l.on_choose_click(move |r, c, action| {
            f((r, c, action));
            done(());
        });
        l.on_reset_row(self.link(|a, r: i32| {
            let Some(click) = at(&Click::ALL, r) else { return };
            let mode = a.tab_mode();
            a.reset("Row reset", |s| s.table_mut(mode).reset_row(click));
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
        let f = self.link(|a, ()| {
            if let Some((before, _)) = a.dialogs.undo.take() {
                a.settings().borrow_mut().clicks = before;
            }
            a.changed();
        });
        l.on_undo(move || f(()));
    }

    fn changed(&self) {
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
        let d = &self.dialogs;
        d.refused.take();
        if d.recording.take().is_some() {
            dialog::record(false);
            self.hotkeys().borrow_mut().resume();
        }
        if let Some(c) = at(&Command::ALL, row) {
            d.recording.set(Some(c));
            self.hotkeys().borrow_mut().pause();
            dialog::record(true);
        }
        self.fill();
    }

    pub fn stop_recording(&self) {
        if self.dialogs.recording.get().is_some() {
            self.record(-1);
        }
    }

    pub fn key_pressed(&self, k: Hotkey) {
        let Some(c) = self.dialogs.recording.get() else { return };
        let result = self.settings().borrow().record(c, k);
        let new = match result {
            Recorded::Waiting => return,
            Recorded::Cancel => return self.record(-1),
            Recorded::Clear => None,
            Recorded::Accept(k) => Some(k),
            Recorded::Refuse(why) => {
                self.record(-1);
                self.dialogs.refused.replace(Some((c, why)));
                return self.fill();
            }
        };
        self.record(-1);
        let taken = self.hotkeys().borrow_mut().set(c, new).is_err();
        if taken {
            self.dialogs.refused.replace(Some((c, "Used by another app".into())));
        } else {
            self.settings().borrow_mut().shortcuts.insert(c, new);
        }
        self.changed();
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
            (_, true, _) => "All modes reset",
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
        let f = self.link(|a, ()| {
            a.dialogs.undo.take();
            a.fill();
        });
        d.undo_end.start(TimerMode::SingleShot, UNDO_TIME, move || f(()));
        self.changed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wrong_list_position_is_ignored() {
        assert_eq!(at(&Click::ALL, 0), Some(Click::ALL[0]));
        assert_eq!(at(&Click::ALL, 3), Some(Click::ALL[3]));
        for i in [-1, 4, i32::MIN, i32::MAX] {
            assert_eq!(at(&Click::ALL, i), None, "{i}");
        }
    }
}
