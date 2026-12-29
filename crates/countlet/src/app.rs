//! Makes all parts, connects them, and passes on what Windows tells. What CountLet does is in the parts.

use crate::{
    vitals::Vitals,
    diag,
    extension::ExtensionTalk,
    page_question::PageQuestion,
    announcer::Announcer,
    browsers::BrowserWatch,
    glance::TrayTip,
    gray::GrayScreen,
    pages::{
        around::AroundPage,
        addresses::AddressesPage, alerts::AlertsPage, browser::BrowserPage, care::CarePage, clicks::ClicksPage, clip::Clip, data::DataPage, dialogs::Dialogs,
        failures::Failures, focus::FocusPage, freeze::FreezePage, help::HelpPage,
        looks::LooksPage, calls::CallsPage, chats::ChatsPage, icons::Icons, notes::NotesPage, snap_apps::SnapAppsPage, picking::Picking, places::PlacesPage, questions::Questions, quiet::QuietPage, ring::RingPage, rings::RingsPage, rules::RulesPage,
        shortcuts::ShortcutsPage, sleep::SleepPage, timer::TimerPage, tour::TourPage, updates::UpdatesPage, usage::UsagePage, Page,
    },
    parts::{
        body::Body, message::Speaker, saved::Saved, shortcuts::Shortcuts, sounds::Sounds, tray_icon::TrayIcon,
        views::Views,
    },
    reminders::Reminders,
    rest::Rest,
    signal::Me,
    timing::{Timing, Told},
    tracking::Tracking,
    updates::Updates,
    usage::Report,
    widget::{away::Away, hand::Hand, indoors::Indoors, placing::Placing, snap::Snap, stage::Stage, travel::Travel},
    win::{
        call,
        hotkeys::ESC,
        hub::{self, News},
        toast, window,
    },
    WidgetState,
};
use countlet_core::{
    log::Deed,
    engine::{Action, State},
    feedback::Crash,
    settings::Command,
};
use slint::{winit_030::WinitWindowAccessor, CloseRequestResponse, ComponentHandle, PhysicalPosition};
use std::{cell::Cell, path::PathBuf, rc::Rc};

pub struct App {
    me: Me<App>,
    saved: Rc<Saved>,
    timing: Rc<Timing>,
    stage: Rc<Stage>,
    snap: Rc<Snap>,
    away: Rc<Away>,
    indoors: Rc<Indoors>,
    placing: Rc<Placing>,
    /// A screen went away with TickLet on it.
    displaced: Cell<bool>,
    hand: Rc<Hand>,
    shortcuts: Rc<Shortcuts>,
    tray: Rc<TrayIcon>,
    tip: Rc<TrayTip>,
    views: Rc<Views>,
    announcer: Rc<Announcer>,
    sounds: Rc<Sounds>,
    tracking: Rc<Tracking>,
    reminders: Rc<Reminders>,
    rest: Rc<Rest>,
    gray: Rc<GrayScreen>,
    browsers: Rc<BrowserWatch>,
    extension: Rc<ExtensionTalk>,
    page_question: Rc<PageQuestion>,
    updates: Rc<Updates>,
    vitals: Rc<Vitals>,
    dialogs: Rc<Dialogs>,
    failures: Rc<Failures>,
    // The pages that Windows has news for.
    timer_page: Rc<TimerPage>,
    alerts_page: Rc<AlertsPage>,
    shortcuts_page: Rc<ShortcutsPage>,
    picking: Rc<Picking>,
    rings: Rc<RingsPage>,
    data: Rc<DataPage>,
    tour: Rc<TourPage>,
    /// It opens by itself.
    around: Rc<AroundPage>,
}

impl App {
    pub fn new(path: PathBuf, usage_path: PathBuf) -> Result<Rc<Self>, Box<dyn std::error::Error>> {
        let saved = Saved::open(path);
        if saved.settings().borrow_mut().restarted() {
            saved.save();
        }
        let sounds = Sounds::new(saved.clone());
        let timing = Timing::new(saved.clone(), sounds.clone());
        let (views, tray, shortcuts) = (Rc::<Views>::default(), Rc::<TrayIcon>::default(), Rc::<Shortcuts>::default());

        // The widget.
        let stage = Stage::new(Body::new()?, saved.clone(), timing.clone(), views.clone());
        let speaker: Rc<dyn Speaker> = stage.clone();
        let announcer = Announcer::new(stage.clone(), sounds.clone());
        let travel = Travel::new(stage.clone());
        let snap = Snap::new(stage.clone(), travel.clone());
        let away = Away::new(stage.clone(), travel, snap.clone(), announcer.clone());
        let indoors = Indoors::new(stage.clone(), snap.clone(), views.clone());
        let placing = Placing::new(stage.clone(), snap.clone(), views.clone());
        let hand = Hand::new(stage.clone(), snap.clone(), away.clone(), views.clone());

        // Usage tracking, and what comes from it.
        let beside = usage_path.clone();
        let tracking = Tracking::new(usage_path, saved.clone(), speaker.clone());
        let tip = TrayTip::new(saved.clone(), timing.clone(), tracking.clone(), tray.clone());
        let rest = Rest::new(stage.clone(), announcer.clone(), tracking.clone());
        let gray = GrayScreen::new(saved.clone());
        let reminders =
            Reminders::new(stage.clone(), announcer.clone(), tracking.clone(), rest.clone(), gray.clone());
        let browsers = BrowserWatch::new(saved.clone(), tracking.clone(), announcer.clone(), views.clone());
        let extension = ExtensionTalk::new(saved.clone(), tracking.clone());
        let page_question = PageQuestion::new(saved.clone(), tracking.clone());
        let updates = Updates::new(stage.clone(), announcer.clone(), rest.clone(), views.clone(), &beside);
        let vitals = Vitals::new(saved.clone());

        // The pages.
        let questions = Questions::new(views.clone());
        let clip = Clip::new(views.clone(), speaker.clone());
        let timer_page =
            TimerPage::new(sounds.clone(), stage.clone(), hand.clone(), questions.clone(), views.clone());
        let alerts_page = AlertsPage::new(
            saved.clone(),
            sounds.clone(),
            announcer.clone(),
            tracking.clone(),
            views.clone(),
            speaker.clone(),
        );
        let shortcuts_page = ShortcutsPage::new(saved.clone(), shortcuts.clone(), views.clone(), questions.clone());
        let icons = Rc::new(Icons::default());
        let rings = RingsPage::new(tracking.clone(), views.clone(), icons.clone());
        let notes = NotesPage::new(views.clone(), snap.clone());
        let rules =
            RulesPage::new(saved.clone(), tracking.clone(), questions.clone(), rings.clone(), views.clone());
        let picking = Picking::new(tracking.clone(), views.clone(), speaker.clone());
        let help =
            HelpPage::new(saved.clone(), questions.clone(), clip.clone(), views.clone(), speaker.clone());
        let data = DataPage::new(tracking.clone(), questions.clone(), views.clone(), speaker.clone());
        let failures = Failures::new(stage.clone(), announcer.clone(), help.clone(), views.clone());
        let focus = FocusPage::new(saved.clone(), tracking.clone(), views.clone(), speaker.clone());
        let tour = TourPage::new(saved.clone());
        let pages: Vec<Rc<dyn Page>> = vec![
            timer_page.clone(),
            UpdatesPage::new(saved.clone(), updates.clone()),
            RingPage::new(stage.clone()),
            LooksPage::new(stage.clone(), hand.clone(), views.clone()),
            alerts_page.clone(),
            QuietPage::new(saved.clone(), tracking.clone()),
            CallsPage::new(saved.clone(), tracking.clone()),
            ChatsPage::new(saved.clone(), tracking.clone()),
            FreezePage::new(saved.clone(), tracking.clone()),
            focus.clone(),
            shortcuts_page.clone(),
            ClicksPage::new(saved.clone(), views.clone()),
            PlacesPage::new(saved.clone(), snap.clone(), away.clone()),
            SnapAppsPage::new(saved.clone(), snap.clone(), placing.clone(), tracking.clone(), notes.clone(), icons),
            notes,
            UsagePage::new(
                saved.clone(),
                tracking.clone(),
                questions.clone(),
                clip.clone(),
                views.clone(),
                speaker.clone(),
            ),
            rings.clone(),
            rules.clone(),
            CarePage::new(
                saved.clone(),
                tracking.clone(),
                rules,
                views.clone(),
                speaker.clone(),
            ),
            SleepPage::new(
                saved.clone(),
                tracking.clone(),
                questions.clone(),
                views.clone(),
                speaker,
                gray.clone(),
            ),
            help,
            AddressesPage::new(saved.clone(), tracking.clone(), questions.clone(), views.clone()),
            BrowserPage::new(saved.clone(), tracking.clone(), views.clone()),
            data.clone(),
            questions,
            clip,
            picking.clone(),
            tour.clone(),
        ];
        let around = AroundPage::new(
            stage.clone(),
            hand.clone(),
            snap.clone(),
            tracking.clone(),
            focus.clone(),
            announcer.clone(),
        );
        let dialogs = Dialogs::new(views.clone(), stage.clone(), pages);

        let app = Rc::new_cyclic(|me| App {
            me: Me::new(me),
            saved,
            timing,
            stage,
            snap,
            away,
            indoors,
            placing,
            displaced: Cell::default(),
            hand,
            shortcuts,
            tray,
            tip,
            views,
            announcer,
            sounds,
            tracking,
            reminders,
            rest,
            gray,
            browsers,
            extension,
            page_question,
            updates,
            vitals,
            dialogs,
            failures,
            timer_page,
            alerts_page,
            shortcuts_page,
            picking,
            rings,
            data,
            tour,
            around,
        });
        app.connect();
        app.listen()?;
        Ok(app)
    }

    /// What one part tells and others need to know.
    fn connect(&self) {
        self.timing.told.connect(self.me.link(App::timer_told));
        self.tracking.frozen_changed.connect(self.me.link(|a, on| a.timing.freeze(on)));
        self.saved.change.connect(self.me.link(|a, ()| {
            a.reminders.follow_theme();
            a.stage.show_or_hide();
            a.announcer.restyle();
            a.sounds.follow_settings();
            a.timing.follow_settings();
            a.rest.follow_settings();
            a.reminders.follow_settings();
            a.gray.sync();
            a.vitals.follow();
            a.extension.follow();
            a.views.fill();
        }));
        self.gray.turned.connect(self.me.link(|a, ()| a.views.fill()));
        self.stage.turned.connect(self.me.link(|a, ()| {
            a.snap.wake();
            a.away.sync();
        }));
        self.hand.wants_panel.connect(self.me.link(|a, ()| a.dialogs.open_panel()));
        self.tray.clicked.connect(self.me.link(|a, ()| a.dialogs.open_panel()));
        // Without its widget CountLet would go on unseen.
        self.stage.body.ui.window().on_close_requested(|| {
            let _ = slint::quit_event_loop();
            CloseRequestResponse::KeepWindowShown
        });
    }

    fn timer_told(&self, t: Told) {
        match t {
            Told::Shows(v) => {
                self.hand.show(&v);
                self.stage.show_or_hide();
                self.timer_page.show(&v);
            }
            Told::Reached(e) => self.announcer.time_told(e),
            Told::Used => self.announcer.timer_is_used(),
            Told::Refused(why) => self.stage.refuse(why),
        }
    }

    /// Receives shortcuts and news from Windows. A shortcut that is already taken is left out.
    fn listen(&self) -> windows::core::Result<()> {
        let hub = hub::start(self.me.link(App::news))?;
        self.shortcuts.listen(hub, &self.saved.settings().borrow());
        self.shortcuts_page.check();
        Ok(())
    }

    /// `last` is how CountLet ended before, if it crashed.
    pub fn start(&self, last: Option<Crash>) -> Result<(), slint::PlatformError> {
        window::hide_in_captures(self.saved.settings().borrow().privacy.hide_in_captures);
        self.show()?;
        self.tray.show()?;
        self.tracking.sync();
        crate::win::startup::repair();
        self.gray.sync();
        self.rest.repair();
        self.failures.start(last);
        call::start(|on| hub::tell(News::Call(on)));
        self.updates.start();
        self.vitals.start();
        self.extension.follow();
        Ok(())
    }

    /// Shows the widget where it was last time.
    fn show(&self) -> Result<(), slint::PlatformError> {
        self.stage.show_look();
        self.timing.refresh();
        self.return_home();
        let body = &self.stage.body;
        // Turned off, it opens where nobody can see it, until it can be hidden.
        let (x, y) = if self.stage.is_off() { (-32_000, -32_000) } else { body.window_spot(body.shape()) };
        body.ui.window().set_position(PhysicalPosition::new(x, y));
        body.ui.show()?;
        let me = self.me.weak();
        slint::spawn_local(async move {
            let Some(app) = me.upgrade() else { return };
            if app.stage.body.ui.window().winit_window().await.is_ok() {
                app.window_is_ready();
            }
        })
        .map_err(|e| slint::PlatformError::Other(e.to_string()))?;
        Ok(())
    }

    fn return_home(&self) {
        self.stage.settle(self.stage.start_place());
        self.stage.keep_floating();
    }

    fn window_is_ready(&self) {
        if let Some(h) = self.stage.body.handle() {
            window::make_floating(h, false);
            window::ignore_raw_input();
        }
        self.stage.show_or_hide();
        // The real scale is known only now.
        self.return_home();
        self.stage.place();
        self.snap.start();
        self.away.sync();
        if self.tour.is_wanted() {
            self.dialogs.open_settings();
        }
    }

    /// Writes what is left. Nothing can be shown any more, so a busy file gets a little more time.
    pub fn end(&self) {
        self.rest.end();
        self.gray.end();
        self.tracking.end();
        toast::clear();
        for _ in 0..5 {
            if self.saved.save_now().is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }

    // ---- What Windows tells ----

    fn news(&self, n: News) {
        match n {
            News::Hotkey(ESC) => self.around.leave(),
            News::Hotkey(id) => self.shortcut(id),
            News::TrayRightClick => self.dialogs.open_menu(),
            News::TrayPointed => self.tray.pointed.send(()),
            News::Overdue => self.timing.refresh(),
            News::OpenedAgain => self.dialogs.open_settings(),
            News::Key(k) => self.shortcuts_page.key_pressed(k),
            News::KeysLost => self.shortcuts_page.stop(),
            News::Release(r) => self.updates.take_release(r),
            News::Installer(file) => self.updates.take_installer(file),
            News::Call(on) => self.call_changed(on),
            News::Extension(relay, word) => self.extension.heard(relay, word),
            News::LeaveBreak => self.rest.skip(),
            News::OwnSound(result) => self.alerts_page.take_own(result),
            News::AppChosen(chosen) => self.picking.take_app(chosen),
            News::Icons(found) => self.rings.take_icons(found),
            News::PlaceChosen(path) => self.data.write(path),
            News::Usage(r) => self.usage_told(&r),
            News::Noted(a) => self.announcer.answered(a),
            News::Failure => self.failures.look(),
            News::Ending => {
                let _ = self.saved.save_now();
                self.rest.end();
                self.tracking.end();
                toast::clear();
                diag::end();
            }
            News::Surroundings => self.surroundings_changed(),
            News::Front(_) => {
                self.away.front_changed();
                self.snap.front_changed();
                self.indoors.look();
            }
            News::Moved(id) => self.snap.window_moved(id),
            News::Gone(id) => self.snap.window_gone(id),
            News::Covered => self.reminders.follow_window(),
            News::Bar(found) => self.snap.bar_found(found),
        }
    }

    #[cfg(test)]
    pub fn ring(&self, a: countlet_core::alerts::Alert) {
        self.sounds.ring(a);
    }

    /// Nothing may cover a call or be heard in it.
    fn call_changed(&self, on: bool) {
        if on {
            self.placing.end(true);
            self.rest.call_began();
            self.sounds.end_ringing();
        }
        self.tracking.in_call(on);
        self.extension.follow();
        self.views.fill();
    }

    fn shortcut(&self, id: i32) {
        diag::did(Deed::ShortcutUsed);
        match self.shortcuts.command(id) {
            Some(Command::StartPause) => self.timing.start_or_pause(),
            Some(Command::Stop) => self.timing.act(Action::Stop),
            Some(Command::Restart) => self.timing.act(Action::Restart),
            Some(Command::SwitchShape) => self.hand.switch_shape(),
            Some(Command::Follow) => self.snap.toggle_follow(),
            None => {}
        }
        self.away.show_for_a_moment();
    }

    fn usage_told(&self, r: &Report) {
        if self.reminders.take(r) || self.extension.take(r) || self.page_question.take(r) {
            return;
        }
        if let Report::Ahead(a) = r {
            return self.timing.expect(*a);
        }
        if matches!(r, Report::Glance { .. }) {
            return self.tip.take(r);
        }
        self.browsers.take(r);
        self.updates.take(r);
        self.tracking.known.take(r);
        self.dialogs.pages().iter().for_each(|p| p.news(r));
        self.views.fill();
    }

    /// Monitors, resolution, taskbar, theme, or waking from sleep.
    fn surroundings_changed(&self) {
        self.tracking.check_pause();
        self.tray.fit();
        self.tray.check();
        self.gray.sync();
        self.rest.fit();
        self.stage.show_look();
        self.reminders.follow_theme();
        self.views.fill();
        self.timing.refresh();
        if self.stage.seat.is_taken() {
            self.snap.screens_changed();
        } else if !self.stage.grip.is_moving() {
            let fitted = self.stage.fitted();
            self.displaced.set(self.displaced.get() || fitted != self.stage.body.shape());
            // Once its screen is there again, it goes back.
            let home = self.displaced.get() && !self.stage.sight.is_full();
            self.stage.settle(if home { self.stage.start_place() } else { fitted });
            self.stage.place();
        }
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

#[cfg(test)]
#[path = "scenarios/mod.rs"]
mod scenarios;

#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    /// Which part of `src` a file belongs to, from the lowest layer up. A file may use only what comes before it.
    const LAYERS: [&[&str]; 6] = [
        &["signal.rs", "lists.rs", "diag.rs", "win", "usage"],
        &["parts"],
        &["timing.rs"],
        &["widget", "announcer.rs"],
        &["tracking.rs", "glance.rs", "reminders.rs", "rest.rs", "gray.rs", "browsers.rs", "extension.rs", "page_question.rs", "updates.rs", "vitals.rs"],
        &["pages"],
    ];

    fn read(path: &Path, all: &mut Vec<(String, String)>) {
        if path.is_dir() {
            fs::read_dir(path).unwrap().for_each(|f| read(&f.unwrap().path(), all));
        } else {
            all.push((path.display().to_string(), fs::read_to_string(path).unwrap()));
        }
    }

    #[test]
    fn no_part_knows_what_is_above_it() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        for (i, layer) in LAYERS.iter().enumerate() {
            let above = LAYERS[i + 1..].iter().flat_map(|l| l.iter()).chain(&["app.rs"]);
            let above: Vec<_> = above.map(|name| format!("{}::", name.trim_end_matches(".rs"))).collect();
            let mut files = Vec::new();
            layer.iter().for_each(|name| read(&src.join(name), &mut files));
            for (path, text) in files {
                let text = text.split("#[cfg(test)]").next().unwrap();
                let imports = text.split("use crate::").skip(1).map(|u| u.split(';').next().unwrap());
                let inline = text.lines().filter(|l| !l.contains("use ")).filter_map(|l| l.split("crate::").nth(1));
                for used in imports.chain(inline) {
                    // Only the first names of a path count, at the start or after a brace of the outer list.
                    let wrong = above.iter().find(|a| {
                        used.starts_with(a.as_str()) || used.lines().any(|l| l.strip_prefix("    ").is_some_and(|l| l.starts_with(a.as_str())))
                    });
                    assert_eq!(wrong, None, "{path}");
                }
            }
        }
    }
}
