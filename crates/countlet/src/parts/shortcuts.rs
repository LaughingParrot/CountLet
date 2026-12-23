//! The shortcuts: which ones Windows gave to Countlet, and recording a new one in the settings window.

use crate::{
    lists::put,
    win::{
        dialog,
        hotkeys::{self, Hotkeys},
    },
    ShortcutRow,
};
use countlet_core::{
    hotkey::Hotkey,
    settings::{Command, Recorded, Settings},
};
use slint::{ModelRc, SharedString, VecModel};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use windows::Win32::Foundation::HWND;

const TAKEN: &str = "In use by another app";

/// What a key has done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Typed {
    Nothing,
    /// Recording is over, and the settings are as before.
    Ended,
    /// The settings may be different now.
    Changed,
}

pub struct Shortcuts {
    keys: RefCell<Hotkeys>,
    recording: Cell<Option<Command>>,
    refused: RefCell<Option<(Command, String)>>,
    rows: Rc<VecModel<ShortcutRow>>,
}

impl Default for Shortcuts {
    fn default() -> Self {
        Shortcuts {
            keys: Hotkeys::new(None).into(),
            recording: Cell::default(),
            refused: RefCell::default(),
            rows: Rc::default(),
        }
    }
}

impl Shortcuts {
    /// Asks Windows for all of them. One that is already taken is left out.
    pub fn listen(&self, window: HWND, s: &Settings) {
        let mut keys = Hotkeys::new(Some(window));
        for (c, k) in &s.shortcuts {
            let _ = keys.set(*c, *k);
        }
        self.keys.replace(keys);
    }

    /// What the shortcut with this number from Windows stands for.
    pub fn command(&self, id: i32) -> Option<Command> {
        self.keys.borrow().command(id)
    }

    /// False if another app has one of them.
    pub fn all_work(&self, s: &Settings) -> bool {
        let keys = self.keys.borrow();
        s.shortcuts.iter().all(|(c, k)| k.is_none() || keys.is_active(*c))
    }

    pub fn recording(&self) -> Option<Command> {
        self.recording.get()
    }

    /// Starts recording a new one, or ends it.
    pub fn record(&self, c: Option<Command>) {
        self.refused.take();
        if self.recording.take().is_some() {
            dialog::record(false);
            self.keys.borrow_mut().resume();
        }
        if c.is_some() {
            self.recording.set(c);
            self.keys.borrow_mut().pause();
            dialog::record(true);
        }
    }

    pub fn type_key(&self, k: Hotkey, settings: &RefCell<Settings>) -> Typed {
        let Some(c) = self.recording.get() else { return Typed::Nothing };
        let result = settings.borrow().record(c, k);
        if matches!(result, Recorded::Waiting) {
            return Typed::Nothing;
        }
        self.record(None);
        let new = match result {
            Recorded::Waiting | Recorded::Cancel => return Typed::Ended,
            Recorded::Refuse(why) => {
                self.refused.replace(Some((c, why)));
                return Typed::Ended;
            }
            Recorded::Clear => None,
            Recorded::Accept(k) => Some(k),
        };
        if self.keys.borrow_mut().set(c, new).is_err() {
            self.refused.replace(Some((c, TAKEN.into())));
        } else {
            settings.borrow_mut().shortcuts.insert(c, new);
        }
        Typed::Changed
    }

    pub fn rows(&self) -> ModelRc<ShortcutRow> {
        self.rows.clone().into()
    }

    pub fn fill(&self, s: &Settings) {
        for (i, c) in Command::ALL.into_iter().enumerate() {
            let key = s.shortcuts.get(&c).copied().flatten();
            let warning = match self.refused.borrow().as_ref() {
                Some((which, text)) if *which == c => text.clone(),
                _ if key.is_some() && !self.keys.borrow().is_active(c) => TAKEN.into(),
                _ => String::new(),
            };
            let keys: Vec<SharedString> =
                key.map(hotkeys::labels).unwrap_or_default().into_iter().map(Into::into).collect();
            let row = ShortcutRow {
                name: c.name().into(),
                detail: c.detail().into(),
                keys: ModelRc::new(VecModel::from(keys)),
                warning: warning.into(),
            };
            put(&self.rows, i, row);
        }
    }
}
