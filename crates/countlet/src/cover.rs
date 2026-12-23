//! The pause screen: a cover over an app or website at its limit. It lies directly above that window, so other apps,
//! the dialogs of the app and Countlet's own windows stay free.

use crate::{
    app::App,
    win::{bars, clock, follow::Under, window},
    CoverWindow,
};
use countlet_core::{
    care::{about, Cover, Reply},
    geometry::Rect,
};
use slint::{winit_030::WinitWindowAccessor, ComponentHandle, PhysicalPosition, PhysicalSize};
use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
};
use windows::Win32::Foundation::HWND;

/// The title bar of an app stays free.
const TITLE: f32 = 40.0;
/// Tabs and address bar of a browser that does not tell where its page is.
const TABS: f32 = 88.0;
/// The buttons always fit, even if the window is smaller.
const LEAST: (f32, f32) = (290.0, 140.0);
const CORNER: f32 = 8.0;
const SOUND_BACK: std::time::Duration = std::time::Duration::from_millis(200);

#[derive(Default)]
pub struct CoverPage {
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

impl App {
    pub fn show_cover(&self, wanted: Option<(Cover, isize)>) {
        self.close_cover();
        let Some((c, under)) = wanted else { return };
        let page = &self.dialogs.cover;
        page.under.set((under, c.site));
        let Some(r) = self.cover_area() else { return };
        let Ok(w) = window::quietly(CoverWindow::new) else { return };
        w.set_dark(self.is_dark());
        w.set_site(c.site);
        w.set_spent(format!("{}: {} today", c.title, about(c.spent)).into());
        let (site, name) = (c.site, c.name.clone());
        let f = self.link(move |a, ()| {
            a.close_cover();
            a.reply(Reply::More { site, name: name.clone() });
        });
        w.on_more(move || f(()));
        let f = self.link(move |a, ()| {
            a.close_cover();
            a.set_free(c.site, &c.name, true);
        });
        w.on_free(move || f(()));
        let f = self.link(|a, ()| a.close_covered_app());
        w.on_close_app(move || f(()));
        w.window().set_position(PhysicalPosition::new(r.x, r.y));
        w.window().set_size(PhysicalSize::new(r.w as u32, r.h as u32));
        if w.show().is_err() {
            return;
        }
        let weak = w.as_weak();
        let f = self.link(|a, ()| a.place_cover());
        let _ = slint::spawn_local(async move {
            let Some(w) = weak.upgrade() else { return };
            if w.window().winit_window().await.is_ok() {
                if let Some(h) = window::handle(w.window()) {
                    window::make_cover(h);
                    f(());
                }
            }
        });
        page.window.replace(Some(w));
        page.watch.replace(Some(Under::new(under)));
    }

    pub fn close_cover(&self) {
        let page = &self.dialogs.cover;
        page.watch.take();
        if let Some(w) = page.window.take() {
            let _ = w.hide();
            // It may be running the code that closes it.
            slint::Timer::single_shot(std::time::Duration::ZERO, move || drop(w));
        }
    }

    /// Nothing while the window cannot be seen.
    fn cover_area(&self) -> Option<Rect> {
        let (under, site) = self.dialogs.cover.under.get();
        let app = HWND(under as *mut c_void);
        let frame = window::frame(app).filter(|_| window::is_open(app) && !bars::is_cloaked(app))?;
        let scale = window::scale_at((frame.x + frame.w / 2, frame.y + frame.h / 2));
        let px = |v: f32| (v * scale).round() as i32;
        let page = if site { window::page_of(app) } else { None };
        let top = if site { px(TABS) } else { title_height(window::above_contents(app, frame), px(TITLE)) };
        Some(area(frame, page, top, (px(LEAST.0), px(LEAST.1))))
    }

    /// Keeps it on its window. Hidden while that is minimised, or on another desktop.
    pub fn place_cover(&self) {
        Under::handled();
        let page = &self.dialogs.cover;
        let Some(h) = page.window.borrow().as_ref().and_then(|w| window::handle(w.window())) else { return };
        let Some(r) = self.cover_area() else { return window::conceal(h, true) };
        let app = HWND(page.under.get().0 as *mut c_void);
        window::lay_over(h, app, r);
        // Windows rounds the lower corners of the app.
        let round = if window::is_maximised(app) { 0 } else { (CORNER * window::scale_at((r.x, r.y))).round() as i32 };
        window::set_outline(h, &[(Rect::new(0, -2 * round, r.w, r.h + 2 * round), round)]);
        window::conceal(h, false);
    }

    pub fn dress_cover(&self) {
        if let Some(w) = self.dialogs.cover.window.borrow().as_ref() {
            w.set_dark(self.is_dark());
        }
    }

    fn close_covered_app(&self) {
        self.usage().borrow().closes_covered();
        let f = self.link(|a, ()| a.ask_covered_to_close());
        // Its sound comes back first.
        slint::Timer::single_shot(SOUND_BACK, move || f(()));
    }

    fn ask_covered_to_close(&self) {
        if self.dialogs.cover.window.borrow().is_none() {
            return;
        }
        let app = HWND(self.dialogs.cover.under.get().0 as *mut c_void);
        // The cover goes as soon as the app is gone. Until then the app may ask whether to save.
        if !window::ask_to_close(app) {
            self.show_message("Couldn't close this app. It may be waiting for an answer");
        }
    }

    /// No limit until midnight, or the usual one again.
    pub fn set_free(&self, site: bool, name: &str, free: bool) {
        self.change_care(|h| {
            for l in h.limits.iter_mut().filter(|l| l.site == site && l.name == name) {
                l.free_until = free.then(clock::next_day);
            }
        });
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
