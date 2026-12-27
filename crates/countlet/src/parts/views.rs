//! The quick panel, the menu of the tray icon and the settings window while they are open, for everyone who has something to show in them.

use crate::{signal::Signal, win::window, Live, MenuWindow, PageName, PanelWindow, SettingsWindow};
use slint::ComponentHandle;
use std::cell::RefCell;
use windows::Win32::Foundation::HWND;

#[derive(Default)]
pub struct Views {
    pub panel: RefCell<Option<PanelWindow>>,
    pub settings: RefCell<Option<SettingsWindow>>,
    /// The menu of the tray icon.
    pub menu: RefCell<Option<MenuWindow>>,
    /// Something they show has changed.
    pub outdated: Signal,
    /// The settings window is wanted, at this page if there is one.
    pub wanted: Signal<Option<PageName>>,
    /// The settings window or TickLet is at another place, or not to be seen any more.
    pub moved: Signal,
}

impl Views {
    pub fn each(&self, f: impl Fn(&Live)) {
        if let Some(p) = self.panel.borrow().as_ref() {
            f(&p.global::<Live>());
        }
        if let Some(s) = self.settings.borrow().as_ref() {
            f(&s.global::<Live>());
        }
        if let Some(m) = self.menu.borrow().as_ref() {
            f(&m.global::<Live>());
        }
    }

    pub fn any_open(&self) -> bool {
        self.panel.borrow().is_some() || self.settings.borrow().is_some() || self.menu.borrow().is_some()
    }

    /// The settings window, unless it is closed or minimised.
    pub fn settings_in_view(&self) -> Option<HWND> {
        let s = self.settings.borrow();
        window::handle(s.as_ref()?.window()).filter(|h| window::is_open(*h))
    }

    /// The mouse is over a window that shows the working TickLet.
    pub fn are_under(&self, mouse: (i32, i32)) -> bool {
        let panel = self.panel.borrow().as_ref().and_then(|p| window::handle(p.window()));
        let mut all = panel.into_iter().chain(self.settings_in_view()).filter_map(window::bounds);
        all.any(|r| r.contains(mouse, 0))
    }

    /// Something is open, but the user cannot see it.
    pub fn hidden(&self) -> bool {
        let small = self.panel.borrow().is_some() || self.menu.borrow().is_some();
        !small && self.settings.borrow().is_some() && self.settings_in_view().is_none()
    }

    /// Brings everything they show up to date.
    pub fn fill(&self) {
        self.outdated.send(());
    }

    pub fn open_page(&self, page: PageName) {
        self.wanted.send(Some(page));
    }

    pub fn open_settings(&self) {
        self.wanted.send(None);
    }
}
