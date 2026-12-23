//! Draws the settings window without opening it: `cargo test -p countlet pictures -- --ignored`, into target/pictures.

use crate::{
    rings::show_example,
    rules_page::{both, draw},
    usage::{
        figures::{Figures, Reach},
        store::{KnownApp, Rows},
    },
    AppEntry, ComponentRow, Live, PanelWindow, SettingsWindow,
};
use countlet_core::{
    browser::Shown,
    report::{Span, Stay},
};
use slint::{
    platform::{
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
        Platform, PointerEventButton, WindowAdapter, WindowEvent,
    },
    ComponentHandle, LogicalPosition, ModelRc, PhysicalSize, PlatformError, Rgb8Pixel, VecModel,
};
use std::{fs, io::Write, path::PathBuf, rc::Rc};

struct Paper(Rc<MinimalSoftwareWindow>);

impl Platform for Paper {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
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
    l.set_version("0.1.0".into());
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
    l.set_licences(crate::help_page::LICENCES.into());
    l.set_privacy(crate::help_page::readable(crate::help_page::PRIVACY).into());
    s.show().unwrap();
    paper.set_size(PhysicalSize::new(SIZE.0, SIZE.1));
    for dark in [true, false] {
        s.set_dark(dark);
        let name = |n: &str| format!("{}-{n}", if dark { "dark" } else { "light" });
        for page in 0..9 {
            s.set_page(page);
            c.take(&name(&format!("page{page}")));
        }
        for (kind, removed) in [(1, ""), (1, "We removed 1 folder path. Please check the text before you share it."), (2, ""), (3, "")] {
            l.set_report_text("Countlet 0.1.0\nWindows 11, build 26300\n\nComponents\nAlert sound: Couldn't play the alert sound\n".into());
            l.set_report_warning("This log contained personal information".into());
            l.set_report_removed(removed.into());
            l.set_report_turn(l.get_report_turn() + 1);
            l.set_report_kind(kind);
            c.take(&name(&format!("report{kind}{}", if removed.is_empty() { "" } else { "-warned" })));
        }
        l.set_report_kind(0);
        s.set_page(4);
        c.take(&name("before-rules"));
        c.click(780.0, 598.0);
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
        s.set_page(8);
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
    let sites = vec![site("docs.example"), site("video.example"), site("mail.example"), site("news.example"), Shown::Private];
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
        (Some(0), 0, &[(1, 28), (2, 6)]),
        (Some(1), 37, &[]),
        (Some(3), 6, &[]),
        (Some(0), 0, &[(0, 11), (4, 5), (1, 14)]),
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
    Figures::new(Reach::Today, &day, Rows { apps, sites, spans, stays })
}

const SCALE: f32 = 2.0;

fn take_sharp(paper: &MinimalSoftwareWindow, name: &str, size: (u32, u32)) {
    let (w, h) = (size.0 * SCALE as u32, size.1 * SCALE as u32);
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
    l.set_usage_on(true);
    s.show().unwrap();
    resize(&paper, SIZE);
    s.set_page(6);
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
    const PANEL: (u32, u32) = (384, 656);
    let paper = sharp_paper();
    let p = PanelWindow::new().unwrap();
    let l = p.global::<Live>();
    l.set_usage_on(true);
    l.set_title("Ready".into());
    l.set_detail("25-minute timer".into());
    l.set_short_detail("25-minute timer".into());
    l.set_minutes(25);
    l.set_sounds(ModelRc::new(VecModel::from(vec!["None".into(), "Soft bell".into()])));
    l.set_sound(1);
    l.on_slice_under(|_, _, _, _, _| -1);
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
    s.set_page(4);
    draw();
    c.click(780.0, 598.0);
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
    s.set_page(8);
    l.set_report_kind(2);
    l.set_report_turn(1);
    draw();
    typed("idea");
    // Sheets of ideas are lower than those of reports.
    c.click(667.0, 498.0);
    assert_eq!(*seen.borrow(), "idea");
}
