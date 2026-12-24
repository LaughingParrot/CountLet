//! The quick panel and the settings window while they are open, for everyone who has something to show in them.

use crate::{signal::Signal, win::window, Live, PanelWindow, SettingsWindow};
use slint::ComponentHandle;
use std::cell::RefCell;
use windows::Win32::Foundation::HWND;

#[derive(Default)]
pub struct Views {
    pub panel: RefCell<Option<PanelWindow>>,
    pub settings: RefCell<Option<SettingsWindow>>,
    /// Something they show has changed.
    pub outdated: Signal,
    /// The settings window is wanted, at this page if there is one.
    pub wanted: Signal<Option<i32>>,
}

impl Views {
    pub fn each(&self, f: impl Fn(&Live)) {
        if let Some(p) = self.panel.borrow().as_ref() {
            f(&p.global::<Live>());
        }
        if let Some(s) = self.settings.borrow().as_ref() {
            f(&s.global::<Live>());
        }
    }

    pub fn any_open(&self) -> bool {
        self.panel.borrow().is_some() || self.settings.borrow().is_some()
    }

    /// The settings window, unless it is closed or minimised.
    pub fn settings_in_view(&self) -> Option<HWND> {
        let s = self.settings.borrow();
        window::handle(s.as_ref()?.window()).filter(|h| window::is_open(*h))
    }

    /// Something is open, but the user cannot see it.
    pub fn hidden(&self) -> bool {
        self.panel.borrow().is_none() && self.settings.borrow().is_some() && self.settings_in_view().is_none()
    }

    /// Brings everything they show up to date.
    pub fn fill(&self) {
        self.outdated.send(());
    }

    pub fn open_page(&self, page: i32) {
        self.wanted.send(Some(page));
    }

    pub fn open_settings(&self) {
        self.wanted.send(None);
    }
}
