//! Recording new shortcuts.

use super::{Page, Place};
use crate::{
    diag,
    lists::at,
    parts::{
        saved::Saved,
        shortcuts::{Shortcuts, Typed},
        views::Views,
    },
    signal::Me,
    Live,
};
use countlet_core::{health::Problem, hotkey::Hotkey, settings::Command};
use std::rc::Rc;

pub struct ShortcutsPage {
    me: Me<ShortcutsPage>,
    saved: Rc<Saved>,
    shortcuts: Rc<Shortcuts>,
    views: Rc<Views>,
}

impl ShortcutsPage {
    pub fn new(saved: Rc<Saved>, shortcuts: Rc<Shortcuts>, views: Rc<Views>) -> Rc<Self> {
        Rc::new_cyclic(|me| ShortcutsPage { me: Me::new(me), saved, shortcuts, views })
    }

    /// Starts recording a shortcut for this row, or stops with -1.
    fn record(&self, row: i32) {
        self.shortcuts.record(at(&Command::ALL, row));
        self.views.fill();
    }

    pub fn stop(&self) {
        if self.shortcuts.recording().is_some() {
            self.record(-1);
        }
    }

    pub fn key_pressed(&self, k: Hotkey) {
        match self.shortcuts.type_key(k, self.saved.settings()) {
            Typed::Nothing => {}
            Typed::Ended => self.views.fill(),
            Typed::Changed => {
                self.check();
                self.saved.changed();
            }
        }
    }

    /// Notes whether every shortcut works.
    pub fn check(&self) {
        let taken = !self.shortcuts.all_work(&self.saved.settings().borrow());
        match (taken, diag::health().problem(Problem::ShortcutTaken.of()).is_some()) {
            (true, false) => diag::failed(Problem::ShortcutTaken, 0),
            (false, true) => diag::works(Problem::ShortcutTaken),
            _ => {}
        }
    }
}

impl Page for ShortcutsPage {
    fn connect(&self, l: &Live<'_>) {
        l.set_shortcuts(self.shortcuts.rows());
        l.on_record(self.me.link(ShortcutsPage::record));
    }

    fn fill(&self, views: &Views) {
        self.shortcuts.fill(&self.saved.settings().borrow());
        views.each(|l| l.set_recording(self.shortcuts.recording().map_or(-1, |c| c as i32)));
    }

    fn leave(&self, _: Place) {
        self.shortcuts.record(None);
    }
}
