//! The pause screens: covers over apps and websites at their limit. Each lies directly above its window and stays
//! there while other apps are used, so other apps, the dialogs of the app and CountLet's own windows stay free.

use super::popup;
use crate::{
    win::{bars, call, follow::Under, screens, window},
    CoverWindow,
};
use countlet_core::{
    care::{about, Cover},
    geometry::Rect,
    settings::at_start,
};
use slint::{ComponentHandle, PhysicalSize};
use std::{
    cell::RefCell,
    ffi::c_void,
    rc::Rc,
};
use windows::Win32::Foundation::HWND;

/// The title bar of an app stays free.
const TITLE: f32 = 40.0;
/// Tabs and address bar of a browser that does not tell where its page is.
const TABS: f32 = 88.0;
/// The buttons always fit, even if the window is smaller.
const LEAST: (f32, f32) = (290.0, 140.0);
const CORNER: f32 = 8.0;

/// What the user wants to do about the limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    More,
    Unlimited,
    CloseApp,
}

/// What was chosen for which limit, on the window with this number.
pub type Chosen = Rc<dyn Fn(Choice, Cover, isize)>;

/// All that are open.
#[derive(Default)]
pub struct PauseScreens(RefCell<Vec<PauseScreen>>);

struct PauseScreen {
    screen: CoverWindow,
    /// The window of the app below.
    under: isize,
    limit: Cover,
    _watch: Under,
    _covering: call::Covering,
}

/// What to cover of a window with this frame. `page` is where a browser shows the website.
fn area(frame: Rect, page: Option<Rect>, top: i32, least: (i32, i32)) -> Rect {
    let inside = |p: &Rect| p.x >= frame.x && p.y > frame.y && p.x + p.w <= frame.x + frame.w && p.y + p.h <= frame.y + frame.h;
    let r = page.filter(inside).unwrap_or(Rect::new(frame.x, frame.y + top, frame.w, frame.h - top));
    let (w, h) = (r.w.max(least.0), r.h.max(least.1));
    Rect::new(r.x - (w - r.w) / 2, r.y, w, h)
}

/// Apps that draw their own title bar say that they have none.
fn title_height(found: i32, usual: i32) -> i32 {
    if (usual / 2..=usual * 2).contains(&found) { found } else { usual }
}

impl PauseScreens {
    /// Opens and closes them so that exactly these windows are covered. In a call none is.
    pub fn show(&self, wanted: &[(Cover, isize)], dark: bool, chosen: Chosen) {
        let wanted = if call::is_on() { &[] } else { wanted };
        let same = |p: &PauseScreen, c: &Cover, window: isize| p.under == window && is_same(&p.limit, c);
        self.keep(|p| wanted.iter().any(|(c, window)| same(p, c, *window)));
        for (c, window) in wanted {
            if !self.0.borrow().iter().any(|p| same(p, c, *window)) {
                let new = PauseScreen::open(c, *window, dark, chosen.clone());
                self.0.borrow_mut().extend(new);
            }
        }
    }

    /// Closes the others.
    fn keep(&self, stays: impl Fn(&PauseScreen) -> bool) {
        let (stay, go): (Vec<_>, Vec<_>) = self.0.take().into_iter().partition(stays);
        self.0.replace(stay);
        go.into_iter().for_each(|p| popup::close(p.screen));
    }

    /// This limit does not hold any more.
    pub fn lift(&self, c: &Cover) {
        self.keep(|p| !is_same(&p.limit, c));
    }

    /// Whether this window is covered.
    pub fn is_over(&self, window: isize) -> bool {
        self.0.borrow().iter().any(|p| p.under == window)
    }

    /// Keeps each on its window.
    pub fn place(&self) {
        Under::handled();
        self.0.borrow().iter().filter_map(|p| Some((p, window::handle(p.screen.window())?))).for_each(|(p, h)| {
            place(h, p.under, p.limit.site);
        });
    }

    pub fn set_dark(&self, dark: bool) {
        self.0.borrow().iter().for_each(|p| p.screen.set_dark(dark));
    }
}

fn is_same(a: &Cover, b: &Cover) -> bool {
    (a.site, &a.name) == (b.site, &b.name)
}

impl PauseScreen {
    fn open(c: &Cover, under: isize, dark: bool, chosen: Chosen) -> Option<PauseScreen> {
        let site = c.site;
        let r = area_over(under, site)?;
        let w = window::quietly(CoverWindow::new).ok()?;
        w.set_dark(dark);
        w.set_site(site);
        w.set_spent(format!("{}: {} today", at_start(&c.title), about(c.spent)).into());
        let tell = |choice| {
            let (chosen, c) = (chosen.clone(), c.clone());
            move || chosen(choice, c.clone(), under)
        };
        w.on_more(tell(Choice::More));
        w.on_free(tell(Choice::Unlimited));
        w.on_close_app(tell(Choice::CloseApp));
        w.window().set_size(PhysicalSize::new(r.w as u32, r.h as u32));
        let shown = popup::show(&w, (r.x, r.y), move |_, h| {
            window::make_cover(h);
            place(h, under, site);
        });
        if !shown {
            return None;
        }
        pretend!(also |d| d.covers.borrow_mut().push(w.as_weak()));
        Some(PauseScreen { screen: w, under, limit: c.clone(), _watch: Under::new(under), _covering: call::Covering::new() })
    }
}

/// Where it belongs, or nothing while the window cannot be seen. `site`: only the page is covered.
fn area_over(under: isize, site: bool) -> Option<Rect> {
    let app = HWND(under as *mut c_void);
    let frame = window::frame(app).filter(|_| window::is_open(app) && !bars::is_cloaked(app))?;
    let scale = screens::scale_at((frame.x + frame.w / 2, frame.y + frame.h / 2));
    let px = |v: f32| (v * scale).round() as i32;
    let page = if site { window::page_of(app) } else { None };
    let top = if site { px(TABS) } else { title_height(window::above_contents(app, frame), px(TITLE)) };
    Some(area(frame, page, top, (px(LEAST.0), px(LEAST.1))))
}

/// Puts the cover `h` directly above its window. Hidden while that is minimised, or on another desktop.
fn place(h: HWND, under: isize, site: bool) {
    let app = HWND(under as *mut c_void);
    let Some(r) = area_over(under, site) else { return window::conceal(h, true) };
    window::lay_over(h, app, r);
    // Windows rounds the lower corners of the app.
    let round = if window::is_maximised(app) { 0 } else { (CORNER * screens::scale_at((r.x, r.y))).round() as i32 };
    window::set_outline(h, &[(Rect::new(0, -2 * round, r.w, r.h + 2 * round), round)]);
    window::conceal(h, false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_leaves_the_title_bar_and_the_tabs_free() {
        let frame = Rect::new(100, 50, 800, 600);
        assert_eq!(area(frame, None, 40, (290, 140)), Rect::new(100, 90, 800, 560));
        let page = Rect::new(101, 170, 798, 479);
        assert_eq!(area(frame, Some(page), 88, (290, 140)), page);
        let elsewhere = Rect::new(-500, 170, 798, 479);
        assert_eq!(area(frame, Some(elsewhere), 88, (290, 140)), Rect::new(100, 138, 800, 512));
    }

    #[test]
    fn a_title_bar_of_its_own() {
        assert_eq!([31, 40, 62].map(|h| title_height(h, 40)), [31, 40, 62]);
        assert_eq!([0, 1, -8, 300].map(|h| title_height(h, 40)), [40; 4]);
    }

    #[test]
    fn its_buttons_fit_over_a_small_window() {
        assert_eq!(area(Rect::new(100, 50, 200, 60), None, 40, (290, 140)), Rect::new(55, 90, 290, 140));
    }
}
