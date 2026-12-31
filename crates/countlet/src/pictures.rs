//! Draws the settings window without opening it: `cargo test -p countlet pictures -- --ignored`, into target/pictures.

use crate::{
    parts::body::Body,
    pages::{
        failures::CRASH_CARD,
        clicks::keys,
        help::{readable, LICENCES, PRIVACY},
        rings::show_example,
        rules::{both, draw},
        sleep::draw_nights,
    },
    usage::{
        figures::{Figures, Reach},
        store::{KnownApp, Rows},
    },
    AppEntry, CardWindow, AroundWindow, ClickCell, ClickRow, ComponentRow, CoverWindow, DataColumn, InboxWindow, Told, DataRow, IconKind, LevelNote, LimitRow, Live, MessageWindow, PageName, PageWord, PanelWindow, PlacingWindow, NoteText, PillWindow, PrivateRow, QuestionWindow, RestWindow,
    SettingsWindow, ShortcutRow, TailForm, TailWindow, WidgetState, WidgetWindow,
};
use countlet_core::{
    browser::Shown,
    care::Notice,
    clicks::{Click, ClickSetup, Column},
    engine::{Mode, State, View},
    health::Problem,
    settings::{Command, Settings},
    nights::{Night, NightReport, Schedule},
    report::{Span, Stay},
};
use slint::{
    platform::{
        software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType},
        Platform, PointerEventButton, WindowAdapter, WindowEvent,
    },
    ComponentHandle, LogicalPosition, ModelRc, PhysicalSize, PlatformError, Rgb8Pixel, SharedString, VecModel,
};
use std::{cell::Cell, fs, io::Write, path::PathBuf, rc::Rc, time::Duration};

struct Paper(Rc<MinimalSoftwareWindow>);

impl Platform for Paper {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }
}

/// Time goes on only when it is told to, so a film does not depend on the speed of the computer.
struct Film(Rc<MinimalSoftwareWindow>, Rc<Cell<Duration>>);

impl Platform for Film {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }

    fn duration_since_start(&self) -> Duration {
        self.1.get()
    }
}

const SIZE: (u32, u32) = (860, 690);

struct Camera {
    paper: Rc<MinimalSoftwareWindow>,
    folder: PathBuf,
}

impl Camera {
    fn take(&self, name: &str) {
        slint::platform::update_timers_and_animations();
        self.paper.request_redraw();
        let mut pixels = vec![Rgb8Pixel::default(); (SIZE.0 * SIZE.1) as usize];
        self.paper.draw_if_needed(|r| {
            r.render(&mut pixels, SIZE.0 as usize);
        });
        let mut file = fs::File::create(self.folder.join(format!("{name}.ppm"))).unwrap();
        writeln!(file, "P6 {} {} 255", SIZE.0, SIZE.1).unwrap();
        file.write_all(&pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect::<Vec<_>>()).unwrap();
    }

    fn click(&self, x: f32, y: f32) {
        let position = LogicalPosition::new(x, y);
        let button = PointerEventButton::Left;
        for e in [
            WindowEvent::PointerMoved { position },
            WindowEvent::PointerPressed { position, button },
            WindowEvent::PointerReleased { position, button },
            WindowEvent::PointerExited,
        ] {
            self.paper.dispatch_event(e);
        }
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn pictures() {
    let paper = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Paper(paper.clone()))).unwrap();
    let folder = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/pictures"));
    fs::create_dir_all(&folder).unwrap();
    let c = Camera { paper: paper.clone(), folder };
    let s = SettingsWindow::new().unwrap();
    let l = s.global::<Live>();
    let apps = "! Password managers\nkeepass.exe\n*wallet*\n/^chat[0-9]/";
    l.set_app_rules(apps.into());
    l.set_site_rules("shop.example\n*bank*\n/(a/".into());
    l.set_usage_on(true);
    l.set_away_mins(5);
    l.set_excepted_text("3 rules".into());
    l.set_excepted_sites_text("None".into());
    l.set_version("1.0.0".into());
    l.set_health_text("All components are working".into());
    let weak = s.as_weak();
    let faulty = Rc::new(VecModel::default());
    l.on_check_rules(move |kind, apps, sites| {
        let s = weak.unwrap();
        draw(&s.global::<Live>(), &both(&apps, &sites), kind as usize, "These rules match 2 apps you have already recorded.", &faulty);
    });
    let entry = |name: &str, file: &str, excepted| AppEntry { name: name.into(), file: file.into(), excepted };
    l.set_apps(ModelRc::new(VecModel::from(vec![entry("KeePass", "keepass.exe", true), entry("Notepad", "notepad.exe", false)])));
    let row = |name: &str, state, text: &str| ComponentRow { name: name.into(), state, text: text.into() };
    l.set_components(ModelRc::new(VecModel::from(vec![
        row("Timer and stopwatch", 0, "Working"),
        row("Alert sound", 2, "Couldn't play the alert sound"),
        row("AI access", 1, "Off"),
    ])));
    l.set_licences(LICENCES.into());
    l.set_privacy(readable(PRIVACY).into());
    s.show().unwrap();
    paper.set_size(PhysicalSize::new(SIZE.0, SIZE.1));
    for dark in [true, false] {
        s.set_dark(dark);
        let name = |n: &str| format!("{}-{n}", if dark { "dark" } else { "light" });
        for (kind, removed) in [(1, ""), (1, "We removed 1 folder path. Please check the text before you share it."), (2, ""), (3, "")] {
            l.set_site_known(true);
            l.set_report_text("CountLet 1.0.0\nWindows 11, build 26300\n\nComponents\nAlert sound: Couldn't play the alert sound\n".into());
            l.set_report_warning("This log contained personal information".into());
            l.set_report_removed(removed.into());
            l.set_report_turn(l.get_report_turn() + 1);
            l.set_report_kind(kind);
            c.take(&name(&format!("report{kind}{}", if removed.is_empty() { "" } else { "-warned" })));
        }
        l.set_report_kind(0);
        s.set_page(PageName::Tracking);
        c.take(&name("before-rules"));
        paper.dispatch_event(WindowEvent::PointerScrolled { position: LogicalPosition::new(500.0, 400.0), delta_x: 0.0, delta_y: -200.0 });
        c.click(780.0, 461.0);
        c.take(&name("rules"));
        c.click(297.0, 141.0);
        c.take(&name("rules-sites"));
        c.click(200.0, 141.0);
        c.click(634.0, 141.0);
        c.take(&name("rules-add"));
        c.click(634.0, 141.0);
        c.click(215.0, 612.0);
        c.take(&name("rules-help"));
        // Beside the sheets, which closes them.
        c.click(5.0, 5.0);
        c.click(590.0, 612.0);
        s.set_page(PageName::Help);
        for (what, x, y) in [("status", 779.0, 453.0), ("licenses", 375.0, 638.0), ("privacy", 437.0, 638.0)] {
            c.click(x, y);
            c.take(&name(what));
            c.click(5.0, 5.0);
        }
        c.take(&name("all-closed"));
    }
}

/// A made-up day, through the calculations of the real one.
fn example_day() -> Figures {
    let app = |name: &str| KnownApp { exe: format!("{name}.exe"), name: name.into() };
    let site = |name: &str| Shown::Site(name.into());
    let apps = ["Google Chrome", "Visual Studio Code", "Microsoft Word", "Spotify", "File Explorer"].map(app).to_vec();
    let sites = vec![site("docs.example"), site("video.example"), site("mail.example"), site("news.example"), Shown::Private, Shown::Page("newtab".into()), Shown::Page("downloads".into())];
    let day = Reach::Today.days();
    let mut at = day[0] + 9 * 3_600_000;
    let (mut spans, mut stays) = (Vec::new(), Vec::new());
    // The app, or a break, and either its minutes or those of each website.
    type Part<'a> = (Option<usize>, i64, &'a [(usize, i64)]);
    let parts: [Part; 11] = [
        (Some(0), 0, &[(2, 9), (0, 24)]),
        (Some(1), 52, &[]),
        (Some(0), 0, &[(0, 18), (3, 7)]),
        (Some(2), 31, &[]),
        (None, 40, &[]),
        (Some(4), 4, &[]),
        (Some(0), 0, &[(1, 28), (5, 3), (2, 6)]),
        (Some(1), 37, &[]),
        (Some(3), 6, &[]),
        (Some(0), 0, &[(0, 11), (4, 5), (6, 2), (1, 14)]),
        (Some(1), 22, &[]),
    ];
    for (app, minutes, seen) in parts {
        let start = at;
        for (site, minutes) in seen {
            stays.push(Stay { start: at, stop: at + minutes * 60_000, span: spans.len(), site: *site });
            at += minutes * 60_000;
        }
        at += minutes * 60_000;
        if app.is_some() {
            spans.push(Span { start, stop: at, app });
        }
    }
    Figures::new(Reach::Today, &day, Rows { apps, sites, spans, stays }, &Default::default())
}

const SCALE: f32 = 2.0;

fn take_sharp(paper: &MinimalSoftwareWindow, name: &str, size: (u32, u32)) {
    let (w, h) = (size.0 * SCALE as u32, size.1 * SCALE as u32);
    // The colours take a moment to change.
    slint::platform::update_timers_and_animations();
    std::thread::sleep(std::time::Duration::from_millis(400));
    slint::platform::update_timers_and_animations();
    paper.request_redraw();
    let mut pixels = vec![Rgb8Pixel::default(); (w * h) as usize];
    paper.draw_if_needed(|r| {
        r.render(&mut pixels, w as usize);
    });
    let folder = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/pictures"));
    fs::create_dir_all(&folder).unwrap();
    let mut file = fs::File::create(folder.join(format!("{name}.ppm"))).unwrap();
    writeln!(file, "P6 {w} {h} 255").unwrap();
    file.write_all(&pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect::<Vec<_>>()).unwrap();
}

fn sharp_paper() -> Rc<MinimalSoftwareWindow> {
    let paper = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Paper(paper.clone()))).unwrap();
    paper.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: SCALE });
    paper
}

fn resize(paper: &MinimalSoftwareWindow, size: (u32, u32)) {
    paper.set_size(PhysicalSize::new(size.0 * SCALE as u32, size.1 * SCALE as u32));
}

#[test]
#[ignore = "makes pictures to look at"]
fn pictures_of_websites_in_the_report() {
    let paper = sharp_paper();
    let s = SettingsWindow::new().unwrap();
    let l = s.global::<Live>();
    show_running(&l);
    s.show().unwrap();
    resize(&paper, SIZE);
    s.set_page(PageName::Report);
    for dark in [true, false] {
        s.set_dark(dark);
        for sites in [false, true] {
            show_example(&l, &example_day(), sites);
            let look = if dark { "dark" } else { "light" };
            take_sharp(&paper, &format!("web-report-{look}-{}", if sites { "sites" } else { "apps" }), SIZE);
        }
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn pictures_of_websites_in_the_panel() {
    const PANEL: (u32, u32) = (384, 524);
    let paper = sharp_paper();
    let p = PanelWindow::new().unwrap();
    let l = p.global::<Live>();
    show_running(&l);
    p.set_ring(true);
    p.show().unwrap();
    resize(&paper, PANEL);
    show_example(&l, &example_day(), false);
    for dark in [true, false] {
        p.set_dark(dark);
        let look = if dark { "dark" } else { "light" };
        paper.dispatch_event(WindowEvent::PointerExited);
        take_sharp(&paper, &format!("web-panel-{look}-apps"), PANEL);
        // On the name of the browser, the first in the list.
        paper.dispatch_event(WindowEvent::PointerMoved { position: LogicalPosition::new(230.0, 458.0) });
        take_sharp(&paper, &format!("web-panel-{look}-sites"), PANEL);
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn pictures_of_usage_tracking() {
    let paper = sharp_paper();
    let c = |x: f32, y: f32| {
        let (position, button) = (LogicalPosition::new(x, y), PointerEventButton::Left);
        paper.dispatch_event(WindowEvent::PointerPressed { position, button });
        paper.dispatch_event(WindowEvent::PointerReleased { position, button });
    };
    let s = SettingsWindow::new().unwrap();
    let l = s.global::<Live>();
    show_running(&l);
    l.set_save_sites(true);
    l.set_usage_today("Recorded today: 4 h 34 min, 11 visits".into());
    l.set_browsers("Google Chrome".into());
    l.set_save_private(true);
    l.set_private_text("Not allowed yet in Microsoft Edge".into());
    let private = |name: &str, state: &str, steps: &str, on| PrivateRow { name: name.into(), state: state.into(), steps: steps.into(), on };
    l.set_private_rows(ModelRc::new(VecModel::from(vec![
        private("Google Chrome", "Private window tracking is on", "Nothing more to do", true),
        private("Microsoft Edge", "Not allowed yet", &format!("{}.", countlet_core::browser::private_steps("msedge.exe")), false),
    ])));
    let page = |word: &str, place, asks| PageWord { word: word.into(), place, asks };
    l.set_page_words(ModelRc::new(VecModel::from(vec![page("downloads", 4, false), page("flags", 0, false), page("rewards", 0, true)])));
    l.set_page_names_text("1 page waits for you to choose where it counts".into());
    l.set_excepted_text("2 rules".into());
    l.set_away_mins(5);
    l.set_keep_years(1);
    l.on_pause_end(|_, _| "Until 7:45 PM".into());
    let strings = |all: &[&str]| ModelRc::new(VecModel::from(all.iter().map(|s| (*s).into()).collect::<Vec<slint::SharedString>>()));
    l.set_page_places(strings(&["Miscellaneous", "New tab", "Settings", "History", "Downloads", "Bookmarks", "Extensions", "New category…"]));
    l.set_addresses(strings(&["video.example/shorts", "docs.example/team/plans"]));
    l.set_addresses_text("video.example/shorts, docs.example/team/plans".into());
    let columns = [("id", 0.0, 0.1), ("start", 0.1, 0.26), ("stop", 0.36, 0.26), ("run", 0.62, 0.25), ("ended", 0.87, 0.13)];
    let columns = columns.map(|(name, from, width)| DataColumn { name: name.into(), from, width });
    let row = |i: i32| {
        let (start, stop) = (format!("2026-12-24 11:{:02}:07.915", 59 - i), format!("2026-12-24 11:{:02}:52.040", 59 - i));
        DataRow { cells: strings(&[&(812 - i).to_string(), &start, &stop, "31 (chrome.exe)", "switched"]) }
    };
    l.set_data_tables(strings(&["focus", "detail", "text", "app", "run", "break", "night"]));
    l.set_data_about("Each time an app was in front, and why that ended. Without a run: not recorded.".into());
    l.set_data_columns(ModelRc::new(VecModel::from(columns.to_vec())));
    l.set_data_rows(ModelRc::new(VecModel::from((0..50).map(row).collect::<Vec<_>>())));
    l.set_data_place("1 to 50 of 812".into());
    l.set_data_on(true);
    s.show().unwrap();
    resize(&paper, SIZE);
    for dark in [true, false] {
        s.set_dark(dark);
        let name = |what: &str| format!("usage-{what}-{}", if dark { "dark" } else { "light" });
        s.set_page(PageName::Tracking);
        take_sharp(&paper, &name("page"), SIZE);
        c(784.0, 299.0);
        take_sharp(&paper, &name("pause"), SIZE);
        c(800.0, 516.0);
        take_sharp(&paper, &name("addresses"), SIZE);
        c(5.0, 5.0);
        s.set_placing(true);
        take_sharp(&paper, &name("pages"), SIZE);
        c(640.0, 235.0);
        take_sharp(&paper, &name("pages-open"), SIZE);
        c(5.0, 5.0);
        s.set_placing(false);
        s.set_allowing(true);
        take_sharp(&paper, &name("private"), SIZE);
        s.set_allowing(false);
        s.set_page(PageName::General);
        s.set_page(PageName::Report);
        c(800.0, 383.0);
        take_sharp(&paper, &name("data"), SIZE);
        c(5.0, 5.0);
    }
}

/// A week with one short night, one unknown and one that the user corrected.
fn example_nights() -> Vec<NightReport> {
    const MIN: i64 = 60_000;
    let first = crate::win::clock::midnight(2026, 12, 16).unwrap();
    // Minutes after the bedtime, and before or after the wake time. Then the use after bedtime.
    let plans = [(10, 5, 0), (25, 20, 14), (75, -10, 66), (-12, 30, 0), (0, 0, 0), (48, 15, 41), (5, -25, 0)];
    let night = |(i, (late, end, used)): (usize, (i64, i64, i64))| {
        let day = first + i as i64 * 24 * 60 * MIN;
        let night = Night::new(day, day + 24 * 60 * MIN, &Schedule { bed: 1410, wake: 420 });
        NightReport {
            night,
            sleep: (i != 4).then_some((night.bed + late * MIN, night.wake + end * MIN)),
            used: if used > 0 { vec![(night.bed, night.bed + used * MIN)] } else { Vec::new() },
            corrected: i == 3,
        }
    };
    plans.into_iter().enumerate().map(night).collect()
}

/// What lies over the screen while TickLet is put into a title bar by hand.
#[test]
#[ignore = "makes pictures to look at"]
fn pictures_of_placing_by_hand() {
    let paper = sharp_paper();
    let w = PlacingWindow::new().unwrap();
    w.set_app("Notepad".into());
    w.set_main(true);
    w.show().unwrap();
    resize(&paper, (900, 500));
    take_sharp(&paper, "placing", (900, 500));
}

/// The window in which a limit is added, and the page with the ways TickLet moves aside.
#[test]
#[ignore = "makes pictures to look at"]
fn pictures_of_limits_and_ways() {
    const TALL: (u32, u32) = (860, 1040);
    let paper = sharp_paper();
    let click = |x: f32, y: f32| {
        let (position, button) = (LogicalPosition::new(x, y), PointerEventButton::Left);
        paper.dispatch_event(WindowEvent::PointerPressed { position, button });
        paper.dispatch_event(WindowEvent::PointerReleased { position, button });
        paper.dispatch_event(WindowEvent::PointerExited);
    };
    let s = SettingsWindow::new().unwrap();
    let l = s.global::<Live>();
    show_running(&l);
    l.set_care_on(true);
    l.set_save_sites(true);
    l.set_save_private(true);
    l.set_browsers("Google Chrome, Microsoft Edge".into());
    let entry = |name: &str, file: &str| AppEntry { name: name.into(), file: file.into(), excepted: false };
    let list = |all: &[AppEntry]| ModelRc::new(VecModel::from(all.to_vec()));
    l.set_apps(list(&[entry("Google Chrome", "chrome.exe"), entry("Notepad", "notepad.exe")]));
    l.set_sites(list(&[entry("docs.example", ""), entry("video.example", "")]));
    l.set_private_browsers(list(&[entry("All browsers together", ""), entry("Firefox", "firefox.exe"), entry("Google Chrome (not connected)", "chrome.exe"), entry("Microsoft Edge", "msedge.exe")]));
    let limit = |name: &str, mins| LimitRow { name: name.into(), used: "12 min used today".into(), part: 0.4, mins, pause: false, free: false };
    l.set_limits(ModelRc::new(VecModel::from(vec![limit("Private browsing in all browsers", 30), limit("Private browsing in Microsoft Edge", 10)])));
    l.set_move_away(true);
    l.set_when_floating(1);
    l.set_snap_title(true);
    l.set_aside_title(true);
    l.set_aside_side(true);
    l.set_aside_corner(true);
    s.show().unwrap();
    resize(&paper, TALL);
    for (look, dark) in [("dark", true), ("light", false)] {
        s.set_dark(dark);
        s.set_page(PageName::Position);
        take_sharp(&paper, &format!("ways-{look}"), TALL);
        s.set_page(PageName::Reminders);
        take_sharp(&paper, &format!("limits-{look}"), TALL);
        click(787.0, 896.0);
        for (i, x) in [(0, 220.0), (1, 300.0), (2, 420.0)] {
            click(x, 354.0);
            take_sharp(&paper, &format!("limit-add{i}-{look}"), TALL);
        }
        click(5.0, 5.0);
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn pictures_of_health() {
    let paper = sharp_paper();
    let s = SettingsWindow::new().unwrap();
    let l = s.global::<Live>();
    show_running(&l);
    l.set_care_state("On. Uses your usage data on this computer".into());
    l.set_break_on(true);
    l.set_break_minutes(50);
    l.set_regular_on(true);
    l.set_regular_minutes(20);
    l.set_regular_text("2 rules".into());
    l.set_rest_minutes(5);
    l.set_rest_later(10);
    l.set_rest_covers(true);
    l.set_notice_seconds(20);
    l.set_gray(true);
    let limit = |name: &str, used: &str, part, mins, pause, free| LimitRow { name: name.into(), used: used.into(), part, mins, pause, free };
    let limits = [limit("Google Chrome", "36 min used today", 0.6, 60, true, false), limit("video.example", "Unlimited until midnight", 1.0, 45, true, true)];
    l.set_limits(ModelRc::new(VecModel::from(limits.to_vec())));
    l.set_sleep_text("7 h 30 min between bedtime and wake time".into());
    l.set_bed(1410);
    l.set_wake(28);
    l.set_sleep_notify(true);
    draw_nights(&l, &Rc::new(VecModel::default()), &example_nights());
    let entry = |name: &str, file: &str, excepted| AppEntry { name: name.into(), file: file.into(), excepted };
    l.set_apps(ModelRc::new(VecModel::from(vec![
        entry("Google Chrome", "chrome.exe", false),
        entry("KeePass", "keepass.exe", true),
        entry("Notepad", "notepad.exe", false),
    ])));
    let c = Camera { paper: paper.clone(), folder: PathBuf::new() };
    s.show().unwrap();
    resize(&paper, SIZE);
    for (look, dark) in [("dark", true), ("light", false)] {
        s.set_dark(dark);
        for on in [true, false] {
            l.set_care_on(on);
            l.set_sleep_on(on);
            let on = if on { "" } else { "-off" };
            for (page, name) in [(PageName::Reminders, "reminders"), (PageName::Sleep, "sleep")] {
                s.set_page(page);
                take_sharp(&paper, &format!("health-{name}{on}-{look}"), SIZE);
                paper.dispatch_event(WindowEvent::PointerScrolled { position: LogicalPosition::new(500.0, 400.0), delta_x: 0.0, delta_y: -900.0 });
                take_sharp(&paper, &format!("health-{name}{on}-end-{look}"), SIZE);
            }
        }
        l.set_care_on(true);
        l.set_sleep_on(true);
        for (page, name, (x, y)) in [(PageName::Reminders, "add", (784.0, 577.0)), (PageName::Sleep, "correct", (410.0, 412.0)), (PageName::Reminders, "rules", (784.0, 361.0))] {
            s.set_page(page);
            take_sharp(&paper, "unused", SIZE);
            paper.dispatch_event(WindowEvent::PointerScrolled { position: LogicalPosition::new(500.0, 400.0), delta_x: 0.0, delta_y: -900.0 });
            take_sharp(&paper, "unused", SIZE);
            c.click(x, y);
            take_sharp(&paper, &format!("health-{name}-{look}"), SIZE);
            c.click(5.0, 5.0);
        }
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn pictures_of_the_pause_screen() {
    let paper = sharp_paper();
    let w = CoverWindow::new().unwrap();
    w.show().unwrap();
    for (name, size) in [("large", (840, 550)), ("middle", (420, 300)), ("least", (290, 140))] {
        resize(&paper, size);
        for (look, dark) in [("dark", true), ("light", false)] {
            w.set_dark(dark);
            w.set_site(!dark);
            w.set_spent(if dark { "Video player: 1 hour today" } else { "video.example: 1 hour 30 minutes today" }.into());
            take_sharp(&paper, &format!("cover-{name}-{look}"), size);
        }
    }
}

fn ground(dark: bool) -> slint::Color {
    let [r, g, b] = countlet_core::settings::Ground::Theme.colour(dark);
    slint::Color::from_rgb_u8(r, g, b)
}

/// Every sign, colour and length that a small message can have.
fn notes() -> Vec<(&'static str, NoteText)> {
    use countlet_core::{alerts::Alert, note::Brief};
    use crate::parts::note::{text, Left};
    let of = |b: Brief, first: &str, second: &str| text(&b, [first, second, if first == "In 10 minutes" { "Skip" } else { "" }], None);
    let counts = |b: Brief, buttons, time: &str, part| text(&b, buttons, Some(&Left { text: time.into(), part }));
    vec![
        ("break-soon", counts(Brief::new(Alert::Break, "Break in", "50 min at the computer"), ["In 10 minutes", "Start now", "Skip"], "0:07", 0.7)),
        ("pause-soon", counts(Brief::new(Alert::Limit, "Pausing in", "1 h today · Video player"), ["15 more minutes", "Unlimited for today", ""], "0:04", 0.4)),
        ("spent", of(Brief::new(Alert::Spent, "Spent 1 h 20 min", ""), "", "")),
        ("time", of(Brief::new(Alert::TimeUp, "Time is up: 25 min", ""), "", "Start again")),
        ("break", of(Brief::new(Alert::Break, "Time for a break?", "50 min at the computer"), "In 10 minutes", "Start break")),
        ("limit", of(Brief::new(Alert::Limit, "Time limit reached", "1 h 20 min today · A video player with quite a long name indeed"), "Unlimited for today", "15 more minutes")),
        ("target", of(Brief::new(Alert::Focus, "Back to your target?", "Away for 2 min"), "End target", "Back to target")),
        ("failure", of(Brief::new(Alert::Failure, "A sound can't be played", "Open Settings to fix it"), "Dismiss", "Open Settings")),
    ]
}

#[test]
#[ignore = "makes pictures to look at"]
fn pictures_of_the_reminder_pill() {
    const PILL: (u32, u32) = (420, 100);
    let paper = sharp_paper();
    let p = PillWindow::new().unwrap();
    p.set_still(true);
    p.set_shown(true);
    p.show().unwrap();
    resize(&paper, PILL);
    for (look, dark) in [("dark", true), ("light", false)] {
        p.set_ground(ground(dark));
        for (name, note) in notes() {
            p.set_note(note);
            for (how, open) in [("", false), ("-open", true)] {
                p.set_open(open);
                take_sharp(&paper, &format!("pill-{look}-{name}{how}"), PILL);
            }
        }
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn pictures_of_the_steps() {
    let paper = sharp_paper();
    let m = MessageWindow::new().unwrap();
    m.set_still(true);
    m.set_shown(true);
    m.set_dark(true);
    m.show().unwrap();
    let all = [
        (0, 1, false, false, "now uses the positions of its buttons", "Not right yet? Say no again"),
        (0, 2, true, false, "a small picture shows where it's free", "Not right yet? Say no again"),
        (1, 3, false, false, "TickLet floats here now", "Drag it to a place that fits, and it stays there"),
        (1, 1, false, true, "this way and place are saved", "You can change it in Settings, Position"),
    ];
    for (i, (from, to, no_positions, fits, text, hint)) in all.into_iter().enumerate() {
        m.set_note(LevelNote { app: "Word".into(), from, to, no_positions, fits, text: text.into(), hint: hint.into() });
        let size = (m.get_full_width().ceil() as u32, m.get_full_height() as u32);
        resize(&paper, size);
        take_sharp(&paper, &format!("steps-{i}"), size);
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn pictures_of_setup() {
    use crate::{Setup, SetupStep, SetupWindow, Theme};
    const SIZE: (u32, u32) = (560, 540);
    let paper = sharp_paper();
    let w = SetupWindow::new().unwrap();
    w.set_folder("C:\\Users\\You\\AppData\\Local\\Programs\\CountLet".into());
    w.set_size_text("22 MB".into());
    w.set_part(0.62);
    w.show().unwrap();
    resize(&paper, SIZE);
    let g = w.global::<Setup>();
    g.set_version("1.4.3".into());
    g.set_still(true);
    let all = [
        ("first", SetupStep::Ready, "", false, 0, true),
        ("update", SetupStep::Ready, "1.3.0", false, 3, false),
        ("web", SetupStep::Working, "", false, 9, true),
        ("older", SetupStep::Ready, "1.9.0", true, 9, true),
        ("working", SetupStep::Working, "1.3.0", false, 14, false),
        ("done", SetupStep::Done, "", false, 20, true),
        ("wish", SetupStep::Done, "", false, 21, false),
        ("wish-again", SetupStep::Done, "1.3.0", false, 21, true),
        ("failed", SetupStep::Failed, "", false, 16, false),
    ];
    for (name, step, old, older, at, dark) in all {
        w.global::<Theme>().set_dark(dark);
        g.set_step(step);
        w.set_old(old.into());
        w.set_older(older);
        w.set_at(at);
        take_sharp(&paper, &format!("setup-{name}"), SIZE);
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn pictures_of_the_goodbye() {
    use crate::{GoodbyeWindow, Setup, SetupStep, Theme};
    const SIZE: (u32, u32) = (560, 540);
    let paper = sharp_paper();
    let w = GoodbyeWindow::new().unwrap();
    w.set_reasons(crate::face::rows());
    w.show().unwrap();
    resize(&paper, SIZE);
    let g = w.global::<Setup>();
    g.set_version("1.4.3".into());
    g.set_still(true);
    for (name, step, reason, forget, dark) in [("ask", SetupStep::Ready, -1, false, true), ("why", SetupStep::Ready, 3, true, false), ("working", SetupStep::Working, 4, false, true), ("done", SetupStep::Done, 1, false, false)] {
        w.global::<Theme>().set_dark(dark);
        g.set_step(step);
        w.set_reason(reason);
        w.set_forget(forget);
        take_sharp(&paper, &format!("goodbye-{name}"), SIZE);
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn pictures_of_the_question_about_a_page() {
    let paper = sharp_paper();
    let q = QuestionWindow::new().unwrap();
    q.set_word("wallet".into());
    q.set_places(strings(["Miscellaneous", "New tab", "Settings", "History", "Downloads", "Bookmarks", "Extensions"].map(str::to_owned).to_vec()));
    q.show().unwrap();
    for (look, dark) in [("dark", true), ("light", false)] {
        q.set_dark(dark);
        for (how, open, naming, saved) in [("ask", false, false, false), ("open", true, false, false), ("name", false, true, false), ("saved", false, false, true)] {
            q.set_open(open);
            q.set_naming(naming);
            q.set_saved(saved);
            let size = (q.get_full_width().ceil() as u32, q.get_full_height().ceil() as u32);
            resize(&paper, size);
            take_sharp(&paper, &format!("question-{how}-{look}"), size);
        }
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn pictures_of_the_messages_below_ticklet() {
    let paper = sharp_paper();
    let w = InboxWindow::new().unwrap();
    let all: Vec<_> = notes().into_iter().filter(|(n, _)| ["break", "limit", "spent"].contains(n)).collect();
    w.set_all(ModelRc::new(VecModel::from(all.into_iter().map(|(_, note)| Told { note, text: "".into() }).collect::<Vec<_>>())));
    w.show().unwrap();
    for (how, open) in [("", false), ("-open", true)] {
        w.set_open(open);
        let size = (w.get_full_width().ceil() as u32, w.get_full_height().ceil() as u32);
        resize(&paper, size);
        for (look, dark) in [("dark", true), ("light", false)] {
            w.set_ground(ground(dark));
            take_sharp(&paper, &format!("inbox{how}-{look}"), size);
        }
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn pictures_of_the_panel_around_ticklet() {
    use countlet_core::{around::{around, press, Deed, Here}, settings::Settings};
    let paper = sharp_paper();
    let w = AroundWindow::new().unwrap();
    w.show().unwrap();
    let mut s = Settings::default();
    (s.usage.on, s.health.on) = (true, true);
    let app = Here { exe: "paint.exe".into(), title: "Paint".into(), in_title_bar: true, ..Default::default() };
    let site = Here { site: Some("meeting.example.com".into()), target_runs: true, ..app.clone() };
    let floating = Here { in_title_bar: false, ..app.clone() };
    let desktop = Here::default();
    press(&mut s, Deed::TimeLimit, &site, 0);
    press(&mut s, Deed::CallApp, &site, 0);
    let all = [("app", &app, true, true), ("site", &site, true, true), ("over", &app, false, true), ("floating", &floating, false, false), ("desktop", &desktop, false, true)];
    for (name, here, snapped, tracks) in all {
        s.usage.on = tracks;
        crate::widget::around::fill(&w, &around(&s, here, 0));
        w.set_snapped(snapped);
        w.set_face_width(if snapped { 92.0 } else { 136.0 });
        w.set_face_height(if snapped { 30.0 } else { 44.0 });
        let size = (w.get_full_width().ceil() as u32, w.get_full_height().ceil() as u32);
        resize(&paper, size);
        for (look, dark) in [("dark", true), ("light", false)] {
            w.set_dark(dark);
            take_sharp(&paper, &format!("around-{name}-{look}"), size);
        }
    }
}

/// What TickLet says, floating in three sizes and in a bar. TickLet itself covers the empty end.
#[test]
#[ignore = "makes pictures to look at"]
fn pictures_of_what_ticklet_says() {
    const TAIL: (u32, u32) = (560, 130);
    let paper = sharp_paper();
    let t = TailWindow::new().unwrap();
    t.set_still(true);
    t.set_shown(true);
    t.show().unwrap();
    resize(&paper, TAIL);
    let forms = [("right", TailForm::Right), ("left", TailForm::Left), ("flap", TailForm::Flap)];
    for (look, dark) in [("dark", true), ("light", false)] {
        t.set_ground(ground(dark));
        // Everything takes minutes. This is for a quick look.
        let few = std::env::var_os("FEW_PICTURES").is_some();
        for (place, size) in [("floating", 1.0), ("small", 0.75), ("large", 2.0), ("bar", 27.0 / 44.0)] {
            if few && !matches!(place, "floating" | "bar") {
                continue;
            }
            t.set_size(size);
            t.set_snapped(place == "bar");
            t.set_body(if place == "bar" { 92.0 * size } else { 128.0 * size });
            for (side, form) in forms {
                t.set_form(form);
                for (name, note) in notes().into_iter().filter(|n| !few || matches!(n.0, "spent" | "break" | "limit")) {
                    t.set_note(note);
                    for (how, open) in [("", false), ("-open", true)] {
                        t.set_open(open);
                        t.set_glow(0.0);
                        take_sharp(&paper, &format!("tail-{look}-{place}-{side}-{name}{how}"), TAIL);
                    }
                }
            }
        }
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn pictures_of_a_break() {
    const SCREEN: (u32, u32) = (1280, 720);
    let paper = sharp_paper();
    let w = RestWindow::new().unwrap();
    w.set_left("4:32".into());
    w.set_part(0.1);
    w.set_again("In 10 minutes".into());
    w.set_main(true);
    w.show().unwrap();
    resize(&paper, SCREEN);
    take_sharp(&paper, "rest", SCREEN);
}

fn strings(all: Vec<String>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(all.into_iter().map(SharedString::from).collect::<Vec<_>>()))
}

/// 16 minutes and 42 seconds are left of 25.
fn show_running(l: &Live<'_>) {
    l.set_state(WidgetState::Running);
    l.set_title("Running".into());
    l.set_detail("Timer, set to 25 minutes. Ends at 5:29 PM".into());
    l.set_left("16:42 left".into());
    l.set_ticklet(true);
    l.set_fraction(0.668);
    l.set_digits(strings(["", "", "", "1", "6", ":", "4", "2"].map(Into::into).to_vec()));
    l.set_time_width(59.3);
    l.set_minutes(25);
    l.set_alert_secs(2);
    l.set_usage_on(true);
    l.set_away_mins(5);
    l.set_excepted_text("3 rules".into());
    l.set_keep_months(3);
    l.set_snap_title(true);
    l.set_follow(true);
    l.set_snap_taskbar(true);
    l.set_move_away(true);
    l.set_startup(true);
    l.on_slice_under(|_, _, _, _, _| -1);
    l.set_focus_short("Study, 1 h".into());
    let usual = Settings::default();
    let shortcuts = Command::ALL.map(|c| ShortcutRow {
        name: c.name().into(),
        detail: c.detail().into(),
        keys: strings(usual.shortcuts[&c].map(|k| k.labels()).unwrap_or_default().into_iter().collect()),
        warning: "".into(),
        is_changed: false,
    });
    l.set_shortcuts(ModelRc::new(VecModel::from(shortcuts.to_vec())));
    let clicks = ClickSetup::default();
    let table = clicks.table(Mode::Timer);
    let rows = Click::ALL.map(|c| {
        let cells = Column::ALL.map(|col| ClickCell { action: table.cell(c, col) as i32, is_changed: false });
        ClickRow { name: c.name().into(), keys: keys(c), cells: ModelRc::new(VecModel::from(cells.to_vec())), is_changed: false }
    });
    l.set_clicks(ModelRc::new(VecModel::from(rows.to_vec())));
}

/// For the README and the design previews: every page as it looks in use.
#[test]
#[ignore = "makes pictures to look at"]
fn pictures_in_use() {
    let paper = sharp_paper();
    let s = SettingsWindow::new().unwrap();
    let l = s.global::<Live>();
    show_running(&l);
    show_example(&l, &example_day(), false);
    s.show().unwrap();
    resize(&paper, SIZE);
    for (look, dark) in [("dark", true), ("light", false)] {
        s.set_dark(dark);
        for (page, name) in [
            (PageName::General, "general"),
            (PageName::Ticklet, "ticklet"),
            (PageName::Shortcuts, "shortcuts"),
            (PageName::Clicks, "clicks"),
            (PageName::Tracking, "tracking"),
            (PageName::Position, "position"),
            (PageName::Ai, "ai"),
        ] {
            s.set_page(page);
            take_sharp(&paper, &format!("use-{name}-{look}"), SIZE);
        }
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn pictures_of_the_panel_in_use() {
    let paper = sharp_paper();
    let p = PanelWindow::new().unwrap();
    show_running(&p.global::<Live>());
    p.set_ring(true);
    p.show().unwrap();
    resize(&paper, (384, 524));
    show_example(&p.global::<Live>(), &example_day(), false);
    for (look, dark) in [("dark", true), ("light", false)] {
        p.set_dark(dark);
        take_sharp(&paper, &format!("use-panel-{look}"), (384, 524));
    }
}

/// The widget itself, with nothing behind it.
#[test]
#[ignore = "makes pictures to look at"]
fn pictures_of_the_widget() {
    const ROOM: (u32, u32) = (218, 100);
    let paper = sharp_paper();
    let w = WidgetWindow::new().unwrap();
    w.set_digits(strings(["", "", "", "1", "6", ":", "4", "2"].map(Into::into).to_vec()));
    w.set_time_width(59.3);
    w.show().unwrap();
    resize(&paper, ROOM);
    let folder = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/pictures"));
    for (look, dark) in [("dark", true), ("light", false)] {
        for (name, disc, state, fraction, action) in [
            ("pill", false, WidgetState::Running, 0.668, IconKind::Dot),
            ("disc", true, WidgetState::Running, 0.668, IconKind::Dot),
            ("pill-paused", false, WidgetState::Paused, 0.4, IconKind::Dot),
            ("disc-paused", true, WidgetState::Paused, 0.4, IconKind::Dot),
            ("pill-pause", false, WidgetState::Running, 0.668, IconKind::Pause),
            ("pill-restart", false, WidgetState::Running, 0.668, IconKind::Restart),
            ("pill-stop", false, WidgetState::Running, 0.668, IconKind::Stop),
            ("pill-settings", false, WidgetState::Running, 0.668, IconKind::Gear),
            ("pill-shape", false, WidgetState::Running, 0.668, IconKind::Shape),
            ("pill-snapped", false, WidgetState::Running, 0.668, IconKind::Dot),
            ("pill-glow", false, WidgetState::Running, 0.668, IconKind::Dot),
            ("pill-snapped-glow", false, WidgetState::Running, 0.668, IconKind::Dot),
            ("pill-minimal-glow", false, WidgetState::Running, 0.668, IconKind::Dot),
            ("disc-glow", true, WidgetState::Running, 0.668, IconKind::Dot),
            ("pill-minimal", false, WidgetState::Running, 0.668, IconKind::Dot),
            ("pill-minimal-paused", false, WidgetState::Paused, 0.4, IconKind::Dot),
            ("disc-pause", true, WidgetState::Running, 0.668, IconKind::Pause),
            ("disc-start", true, WidgetState::Paused, 0.4, IconKind::Play),
            ("disc-restart", true, WidgetState::Running, 0.668, IconKind::Restart),
            ("disc-stop", true, WidgetState::Running, 0.668, IconKind::Stop),
            ("disc-settings", true, WidgetState::Running, 0.668, IconKind::Gear),
            ("disc-shape", true, WidgetState::Running, 0.668, IconKind::Shape),
            ("disc-nothing", true, WidgetState::Ready, 1.0, IconKind::GreyStop),
            ("disc-over", true, WidgetState::TimeUp, 1.0, IconKind::Dot),
        ] {
            let glows = name.ends_with("glow");
            w.set_breathes(false);
            slint::platform::update_timers_and_animations();
            w.set_breathes(glows);
            w.set_quiet(name.starts_with("pill-snapped") || name.contains("minimal"));
            w.set_minimal(name.contains("minimal"));
            w.set_final_text(if state == WidgetState::TimeUp { "25 min" } else { "" }.into());
            w.set_action(action);
            w.set_dark(dark);
            w.set_ground(ground(dark));
            w.set_disc(disc);
            w.set_state(state);
            w.set_fraction(fraction);
            // The light is strongest from 0.4 to 0.5 of a breath.
            for _ in 0..if glows { 26 } else { 12 } {
                std::thread::sleep(std::time::Duration::from_millis(61));
                slint::platform::update_timers_and_animations();
            }
            paper.request_redraw();
            let (x, y) = (ROOM.0 * SCALE as u32, ROOM.1 * SCALE as u32);
            let mut pixels = vec![PremultipliedRgbaColor::default(); (x * y) as usize];
            paper.draw_if_needed(|r| {
                r.render(&mut pixels, x as usize);
            });
            let bytes: Vec<u8> = pixels.iter().flat_map(|p| [p.red, p.green, p.blue, p.alpha]).collect();
            fs::write(folder.join(format!("widget-{name}-{look}.{x}x{y}.rgba")), bytes).unwrap();
        }
    }
}

/// The widget in the moving picture of the README. `docs/images/film.py` puts it over a window, with the same times.
#[test]
#[ignore = "makes pictures to look at"]
fn pictures_of_the_film() {
    const ROOM: (u32, u32) = (218, 100);
    const PER_SECOND: u64 = 25;
    const END: f32 = 16.5;
    /// The last seconds of the timer begin here.
    const CUT: f32 = 11.0;
    let now = Rc::new(Cell::new(Duration::ZERO));
    let paper = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Film(paper.clone(), now.clone()))).unwrap();
    paper.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: SCALE });
    let body = Body::new().unwrap();
    let w = &body.ui;
    w.set_dark(true);
    w.show().unwrap();
    resize(&paper, ROOM);
    let folder = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/pictures"));
    fs::create_dir_all(&folder).unwrap();
    let mut film = std::io::BufWriter::new(fs::File::create(folder.join("film.436x200.frames")).unwrap());
    let mut pixels = vec![PremultipliedRgbaColor::default(); (ROOM.0 * ROOM.1 * 4) as usize];
    // In the second before the film, the digits come to rest.
    for frame in 0..PER_SECOND + (END * PER_SECOND as f32) as u64 {
        now.set(Duration::from_millis(frame * 1000 / PER_SECOND));
        let t = frame.saturating_sub(PER_SECOND) as f32 / PER_SECOND as f32;
        let during = |from: f32, to: f32| t >= from && t < to;
        let snapped = during(3.4, 6.3);
        w.set_quiet(snapped);
        w.set_size(if snapped { 0.68 } else { 1.0 });
        w.set_disc(during(8.0, CUT));
        w.set_action(if during(2.2, 3.4) || during(6.3, 7.4) { IconKind::Restart } else { IconKind::Dot });
        let left = if t < CUT { 1002 - t.min(9.6) as u64 } else { 3_u64.saturating_sub((t - CUT) as u64) };
        let state = match left {
            0 => State::TimeUp,
            _ if during(9.6, CUT) => State::Paused,
            _ => State::Running,
        };
        let fraction = left as f32 / 1500.0;
        body.show_time(&View { secs: left, fraction, state, low: t >= CUT, final_time: None, alerting: false }, false);
        slint::platform::update_timers_and_animations();
        paper.request_redraw();
        paper.draw_if_needed(|r| {
            r.render(&mut pixels, (ROOM.0 * 2) as usize);
        });
        if frame < PER_SECOND {
            continue;
        }
        film.write_all(&pixels.iter().flat_map(|p| [p.red, p.green, p.blue, p.alpha]).collect::<Vec<_>>()).unwrap();
    }
}

/// One breath of the running widget, in every look, one picture for each 60 ms.
#[test]
#[ignore = "makes pictures to look at"]
fn pictures_of_a_breath() {
    const ROOM: (u32, u32) = (218, 100);
    const STEP: u64 = 60;
    let now = Rc::new(Cell::new(Duration::ZERO));
    let paper = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Film(paper.clone(), now.clone()))).unwrap();
    paper.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: SCALE });
    let w = WidgetWindow::new().unwrap();
    w.set_digits(strings(["", "", "", "1", "6", ":", "4", "2"].map(Into::into).to_vec()));
    w.set_time_width(59.3);
    w.set_state(WidgetState::Running);
    w.set_fraction(0.668);
    w.set_action(IconKind::Dot);
    w.show().unwrap();
    resize(&paper, ROOM);
    let folder = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/pictures"));
    fs::create_dir_all(&folder).unwrap();
    let mut film = std::io::BufWriter::new(fs::File::create(folder.join("breath.436x200.frames")).unwrap());
    let mut pixels = vec![PremultipliedRgbaColor::default(); (ROOM.0 * ROOM.1 * 4) as usize];
    let wait = |steps: u64| {
        for _ in 0..steps {
            now.set(now.get() + Duration::from_millis(STEP));
            slint::platform::update_timers_and_animations();
        }
    };
    for (dark, look) in [true, false].into_iter().flat_map(|dark| ["pill", "battery", "minimal", "disc"].map(|look| (dark, look))) {
        w.set_breathes(false);
        w.set_dark(dark);
            w.set_ground(ground(dark));
        w.set_disc(look == "disc");
        w.set_quiet(matches!(look, "battery" | "minimal"));
        w.set_minimal(look == "minimal");
        wait(20);
        w.set_breathes(true);
        for _ in 0..60 {
            wait(1);
            paper.request_redraw();
            paper.draw_if_needed(|r| {
                r.render(&mut pixels, (ROOM.0 * 2) as usize);
            });
            film.write_all(&pixels.iter().flat_map(|p| [p.red, p.green, p.blue, p.alpha]).collect::<Vec<_>>()).unwrap();
        }
    }
}

/// The mouse comes to snapped TickLet and it grows, one picture for each 30 ms. Drawn as in the real window, where only
/// what has changed is drawn again.
#[test]
#[ignore = "makes pictures to look at"]
fn pictures_of_growing() {
    const ROOM: (u32, u32) = (218, 100);
    let now = Rc::new(Cell::new(Duration::ZERO));
    let paper = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    slint::platform::set_platform(Box::new(Film(paper.clone(), now.clone()))).unwrap();
    paper.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: SCALE });
    let w = WidgetWindow::new().unwrap();
    w.set_digits(strings(["", "", "", "1", "6", ":", "4", "2"].map(Into::into).to_vec()));
    w.set_time_width(59.3);
    w.set_state(WidgetState::Running);
    w.set_fraction(0.668);
    w.set_dark(true);
    w.set_ground(ground(true));
    w.show().unwrap();
    resize(&paper, ROOM);
    let folder = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/pictures"));
    fs::create_dir_all(&folder).unwrap();
    let mut film = std::io::BufWriter::new(fs::File::create(folder.join("growing.436x200.frames")).unwrap());
    let mut pixels = vec![PremultipliedRgbaColor::default(); (ROOM.0 * ROOM.1 * 4) as usize];
    let mut step = |ms: u64| {
        now.set(now.get() + Duration::from_millis(ms));
        slint::platform::update_timers_and_animations();
        paper.draw_if_needed(|r| {
            r.render(&mut pixels, (ROOM.0 * 2) as usize);
        });
        pixels.iter().flat_map(|p| [p.red, p.green, p.blue, p.alpha]).collect::<Vec<_>>()
    };
    // Every ring in turn, at five moments.
    let mut rings = std::io::BufWriter::new(fs::File::create(folder.join("rings.436x200.frames")).unwrap());
    w.set_disc(true);
    w.set_breathes(true);
    for d in countlet_core::settings::Design::ALL {
        w.set_design(crate::widget::ring::design_of(d));
        for (i, f) in [1.0, 0.8, 0.5, 0.24, 0.05].into_iter().enumerate() {
            w.set_fraction(f);
            w.set_dark(i != 2);
            w.set_ground(ground(i != 2));
            (0..23).for_each(|_| drop(step(40)));
            rings.write_all(&step(40)).unwrap();
        }
    }
    w.set_design(Default::default());
    w.set_fraction(0.668);
    w.set_dark(true);
    w.set_ground(ground(true));
    for (minimal, disc) in [(false, false), (true, false), (false, true)] {
        w.set_minimal(minimal);
        w.set_disc(disc);
        w.set_quiet(true);
        w.set_size(0.72);
        w.set_breathes(true);
        (0..40).for_each(|_| drop(step(60)));
        w.set_quiet(false);
        w.set_disc(false);
        w.set_size(1.0);
        w.set_action(IconKind::Pause);
        w.set_redraw(!w.get_redraw());
        for _ in 0..16 {
            film.write_all(&step(30)).unwrap();
        }
        w.set_action(IconKind::Dot);
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn pictures_of_notes() {
    let paper = sharp_paper();
    let card = CardWindow::new().unwrap();
    card.show().unwrap();
    resize(&paper, (350, 170));
    let failure = Problem::ShortcutTaken;
    let [title, detail] = Notice::Break { used: 50 * 60_000 }.texts(0);
    for (name, texts) in [
        ("break", [title.as_str(), &detail, "In 10 minutes", "Start break"]),
        ("spent", ["5 seconds spent here today", "Regular reminder", "", ""]),
        ("failure", [failure.title(), failure.detail(), "Dismiss", "Open Settings"]),
        ("crash", CRASH_CARD),
        ("break-soon", ["Your break starts in 0:07", &detail, "In 10 minutes", "Start now"]),
        ("pause-soon", ["Video player pauses in 0:04", "You have used it for 1 hour today.", "15 more minutes", "Unlimited for today"]),
    ] {
        card.set_left(match name {
            "break-soon" => 0.7,
            "pause-soon" => 0.4,
            _ => -1.0,
        });
        card.set_warns(name == "pause-soon");
        let [title, detail, first, second] = texts.map(SharedString::from);
        card.set_name(title);
        card.set_detail(detail);
        card.set_first(first);
        card.set_second(second);
        card.set_third(if name.starts_with("break") { "Skip".into() } else { SharedString::new() });
        for (look, dark) in [("dark", true), ("light", false)] {
            card.set_dark(dark);
            take_sharp(&paper, &format!("card-{name}-{look}"), (350, 170));
        }
    }
}

/// The rules editor and the report take the keyboard at once, without a click into them.
#[test]
fn typing_starts_at_once() {
    let paper = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Paper(paper.clone()))).unwrap();
    let c = Camera { paper: paper.clone(), folder: PathBuf::new() };
    let s = SettingsWindow::new().unwrap();
    let l = s.global::<Live>();
    l.set_usage_on(true);
    let seen = Rc::new(std::cell::RefCell::new(String::new()));
    let to = seen.clone();
    l.on_check_rules(move |_, apps, sites| drop(to.replace(format!("{apps}|{sites}"))));
    let to = seen.clone();
    l.on_copy_report(move |typed, _| drop(to.replace(typed.into())));
    s.show().unwrap();
    paper.set_size(PhysicalSize::new(SIZE.0, SIZE.1));
    paper.dispatch_event(WindowEvent::WindowActiveChanged(true));
    let draw = || {
        slint::platform::update_timers_and_animations();
        paper.request_redraw();
        let mut pixels = vec![Rgb8Pixel::default(); (SIZE.0 * SIZE.1) as usize];
        paper.draw_if_needed(|r| {
            r.render(&mut pixels, SIZE.0 as usize);
        });
    };
    let typed = |text: &str| {
        for t in text.chars() {
            paper.dispatch_event(WindowEvent::KeyPressed { text: t.into() });
            paper.dispatch_event(WindowEvent::KeyReleased { text: t.into() });
        }
        draw();
    };
    s.set_page(PageName::Tracking);
    draw();
    paper.dispatch_event(WindowEvent::PointerScrolled { position: LogicalPosition::new(500.0, 400.0), delta_x: 0.0, delta_y: -200.0 });
    c.click(780.0, 461.0);
    draw();
    typed("ab*");
    assert_eq!(*seen.borrow(), "ab*|");
    c.click(297.0, 141.0);
    draw();
    typed("x.y");
    assert_eq!(*seen.borrow(), "ab*|x.y");
    // Also after looking at the help, which Escape closes.
    c.click(215.0, 612.0);
    draw();
    typed("\u{1b}z");
    assert_eq!(*seen.borrow(), "ab*|x.yz");
    c.click(590.0, 612.0);
    s.set_page(PageName::Help);
    l.set_report_kind(2);
    l.set_report_turn(1);
    draw();
    typed("idea");
    // Sheets of ideas are lower than those of reports.
    c.click(667.0, 498.0);
    assert_eq!(*seen.borrow(), "idea");
}
