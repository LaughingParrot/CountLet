//! Changing the shortcuts.

use super::{
    questions::{Question, Questions},
    Page, Place,
};
use crate::{
    diag,
    lists::at,
    parts::{
        saved::Saved,
        shortcuts::{Shortcuts, Typed},
        views::Views,
    },
    signal::Me,
    Live, PageName,
};
use countlet_core::{health::Problem, hotkey::Hotkey, settings::Command};
use slint::ComponentHandle;
use std::rc::Rc;

pub struct ShortcutsPage {
    me: Me<ShortcutsPage>,
    saved: Rc<Saved>,
    shortcuts: Rc<Shortcuts>,
    views: Rc<Views>,
    questions: Rc<Questions>,
}

impl ShortcutsPage {
    pub fn new(saved: Rc<Saved>, shortcuts: Rc<Shortcuts>, views: Rc<Views>, questions: Rc<Questions>) -> Rc<Self> {
        Rc::new_cyclic(|me| ShortcutsPage { me: Me::new(me), saved, shortcuts, views, questions })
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
        self.show(self.shortcuts.type_key(k, self.saved.settings()));
    }

    /// -1 stands for all of them.
    fn reset(&self, row: i32) {
        let which = at(&Command::ALL, row);
        if which.is_some() || row == -1 {
            self.show(self.shortcuts.reset(which, self.saved.settings()));
        }
    }

    fn show(&self, done: Typed) {
        match done {
            Typed::Nothing => {}
            Typed::Ended => self.views.fill(),
            Typed::Changed => {
                self.check();
                self.saved.changed();
            }
        }
    }

    /// Some shortcuts would be lost. `then` runs if the user gives them up.
    fn ask(&self, then: impl FnOnce(&Views) + 'static) {
        let detail = "A shortcut with a yellow warning can't be saved. Change it, or your edits to it are discarded.";
        let question = Question::new("Some shortcuts aren't saved", detail, "Discard edits").with_back("Change shortcuts");
        let (shortcuts, views) = (self.shortcuts.clone(), self.views.clone());
        self.questions.ask(question, move || {
            shortcuts.discard();
            views.fill();
            then(&views);
        });
    }

    /// The user wants to go to another page.
    fn go_to(&self, page: PageName) {
        self.ask(move |views| views.open_page(page));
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
        l.on_reset_shortcut(self.me.link(ShortcutsPage::reset));
        l.on_leave_shortcuts(self.me.link(ShortcutsPage::go_to));
    }

    fn fill(&self, views: &Views) {
        self.shortcuts.fill(&self.saved.settings().borrow());
        views.each(|l| {
            l.set_recording(self.shortcuts.recording().map_or(-1, |c| c as i32));
            l.set_shortcuts_unsaved(self.shortcuts.has_unsaved());
        });
    }

    fn holds(&self) -> bool {
        let holds = self.shortcuts.has_unsaved();
        if holds {
            self.shortcuts.record(None);
            self.ask(|views| {
                let settings = views.settings.borrow().as_ref().map(ComponentHandle::clone_strong);
                if let Some(s) = settings {
                    s.invoke_dismiss();
                }
            });
        }
        holds
    }

    fn leave(&self, at: Place) {
        self.shortcuts.record(None);
        if at == Place::Settings {
            self.shortcuts.discard();
        }
    }
}
