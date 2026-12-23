//! Draws the settings window without opening it: `cargo test -p countlet pictures -- --ignored`, into target/pictures.

use crate::{
    rules_page::{both, draw},
    AppEntry, ComponentRow, Live, SettingsWindow,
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
