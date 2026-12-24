//! The pause screen: a cover over an app or website at its limit. It lies directly above that window, so other apps,
//! the dialogs of the app and CountLet's own windows stay free.

use super::popup;
use crate::{
    win::{bars, follow::Under, window},
    CoverWindow,
};
use countlet_core::{
    care::{about, Cover},
    geometry::Rect,
};
use slint::{ComponentHandle, PhysicalSize};
use std::{
    cell::{Cell, RefCell},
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

#[derive(Default)]
pub struct PauseScreen {
    window: RefCell<Option<CoverWindow>>,
    /// The window of the app, and whether only its page is covered.
    under: Cell<(isize, bool)>,
    watch: RefCell<Option<Under>>,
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

impl PauseScreen {
    pub fn show(self: &Rc<Self>, c: &Cover, under: isize, dark: bool, chosen: impl Fn(Choice) + Clone + 'static) {
        self.close();
        self.under.set((under, c.site));
        let Some(r) = self.area() else { return };
        let Ok(w) = window::quietly(CoverWindow::new) else { return };
        w.set_dark(dark);
        w.set_site(c.site);
        w.set_spent(format!("{}: {} today", c.title, about(c.spent)).into());
        let tell = |choice| {
            let chosen = chosen.clone();
            move || chosen(choice)
        };
        w.on_more(tell(Choice::More));
        w.on_free(tell(Choice::Unlimited));
        w.on_close_app(tell(Choice::CloseApp));
        w.window().set_size(PhysicalSize::new(r.w as u32, r.h as u32));
        let me = Rc::downgrade(self);
        let shown = popup::show(&w, (r.x, r.y), move |_, h| {
            window::make_cover(h);
            if let Some(me) = me.upgrade() {
                me.place();
            }
        });
        if shown {
            pretend!(also |d| d.cover.replace(w.as_weak()));
            self.window.replace(Some(w));
            self.watch.replace(Some(Under::new(under)));
        }
    }

    pub fn close(&self) {
        self.watch.take();
        if let Some(w) = self.window.take() {
            popup::close(w);
        }
    }

    /// The window of the app below, while it is covered.
    pub fn app(&self) -> Option<HWND> {
        self.window.borrow().is_some().then(|| self.under())
    }

    fn under(&self) -> HWND {
        HWND(self.under.get().0 as *mut c_void)
    }

    /// Nothing while the window cannot be seen.
    fn area(&self) -> Option<Rect> {
        let (app, site) = (self.under(), self.under.get().1);
        let frame = window::frame(app).filter(|_| window::is_open(app) && !bars::is_cloaked(app))?;
        let scale = window::scale_at((frame.x + frame.w / 2, frame.y + frame.h / 2));
        let px = |v: f32| (v * scale).round() as i32;
        let page = if site { window::page_of(app) } else { None };
        let top = if site { px(TABS) } else { title_height(window::above_contents(app, frame), px(TITLE)) };
        Some(area(frame, page, top, (px(LEAST.0), px(LEAST.1))))
    }

    /// Keeps it on its window. Hidden while that is minimised, or on another desktop.
    pub fn place(&self) {
        Under::handled();
        let Some(h) = self.window.borrow().as_ref().and_then(|w| window::handle(w.window())) else { return };
        let Some(r) = self.area() else { return window::conceal(h, true) };
        let app = self.under();
        window::lay_over(h, app, r);
        // Windows rounds the lower corners of the app.
        let round = if window::is_maximised(app) { 0 } else { (CORNER * window::scale_at((r.x, r.y))).round() as i32 };
        window::set_outline(h, &[(Rect::new(0, -2 * round, r.w, r.h + 2 * round), round)]);
        window::conceal(h, false);
    }

    pub fn set_dark(&self, dark: bool) {
        if let Some(w) = self.window.borrow().as_ref() {
            w.set_dark(dark);
        }
    }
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
