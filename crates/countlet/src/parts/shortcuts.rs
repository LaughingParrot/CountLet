//! The shortcuts: which ones Windows gave to CountLet, and changing them in the settings window.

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
    key_edits::KeyEdits,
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
    /// What the user has changed and cannot be saved yet.
    edits: RefCell<KeyEdits>,
    recording: Cell<Option<Command>>,
    refused: RefCell<Option<(Command, String)>>,
    rows: Rc<VecModel<ShortcutRow>>,
}

impl Default for Shortcuts {
    fn default() -> Self {
        Shortcuts {
            keys: Hotkeys::new(None).into(),
            edits: RefCell::default(),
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
        let new = match Recorded::of(k) {
            Recorded::Waiting => return Typed::Nothing,
            Recorded::Cancel => {
                self.record(None);
                return Typed::Ended;
            }
            Recorded::Refuse(why) => {
                self.record(None);
                self.refused.replace(Some((c, why)));
                return Typed::Ended;
            }
            Recorded::Clear => None,
            Recorded::Accept(k) => Some(k),
        };
        self.record(None);
        self.change([(c, new)], settings)
    }

    /// Back to the default, for one action or for all.
    pub fn reset(&self, c: Option<Command>, settings: &RefCell<Settings>) -> Typed {
        self.record(None);
        let all = Command::ALL.into_iter().filter(|a| c.is_none_or(|c| c == *a));
        self.change(all.map(|c| (c, c.default_key())), settings)
    }

    /// Saves what can be saved. The rest waits on the page, with a warning.
    fn change(&self, new: impl IntoIterator<Item = (Command, Option<Hotkey>)>, settings: &RefCell<Settings>) -> Typed {
        let (mut edits, mut s) = (self.edits.borrow_mut(), settings.borrow_mut());
        new.into_iter().for_each(|(c, k)| edits.set(&s.shortcuts, c, k));
        loop {
            let ready = edits.ready(&s.shortcuts);
            let taken = self.keys.borrow_mut().set_all(&ready);
            if taken.is_empty() {
                s.shortcuts.extend(&ready);
                edits.done(&ready);
                return Typed::Changed;
            }
            taken.into_iter().for_each(|c| edits.refuse(c));
        }
    }

    /// Whether the page shows something that is not saved.
    pub fn has_unsaved(&self) -> bool {
        !self.edits.borrow().is_empty()
    }

    pub fn discard(&self) {
        self.edits.borrow_mut().discard();
    }

    pub fn rows(&self) -> ModelRc<ShortcutRow> {
        self.rows.clone().into()
    }

    pub fn fill(&self, s: &Settings) {
        let (edits, saved) = (self.edits.borrow(), &s.shortcuts);
        for (i, c) in Command::ALL.into_iter().enumerate() {
            let key = edits.key(saved, c);
            let refused = self.refused.borrow().as_ref().filter(|r| r.0 == c).map(|r| r.1.clone());
            let silent = || (key.is_some() && !self.keys.borrow().is_active(c)).then(|| TAKEN.into());
            let warning = refused.or_else(|| edits.warning(saved, c)).or_else(silent).unwrap_or_default();
            let keys: Vec<SharedString> =
                key.map(hotkeys::labels).unwrap_or_default().into_iter().map(Into::into).collect();
            let row = ShortcutRow {
                name: c.name().into(),
                detail: c.detail().into(),
                keys: ModelRc::new(VecModel::from(keys)),
                warning: warning.into(),
                is_changed: key != c.default_key(),
            };
            put(&self.rows, i, row);
        }
    }
}
