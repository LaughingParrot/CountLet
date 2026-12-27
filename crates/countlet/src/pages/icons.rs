//! The icons in the usage report. They are looked for when a line first needs one, and forgotten with the window.

use crate::{
    usage::store::KnownApp,
    win::icons::{self, Icon},
};
use slint::Image;
use std::{cell::RefCell, collections::{hash_map::Entry, HashMap}};

#[derive(Default)]
pub struct Icons {
    /// By the file name of the app in lower case. Nothing for one that is looked for or has none.
    known: RefCell<HashMap<String, Option<Image>>>,
}

impl Icons {
    /// Looks for those that nobody has looked for yet.
    pub fn want<'a>(&self, apps: impl Iterator<Item = &'a KnownApp>) {
        let mut known = self.known.borrow_mut();
        let mut new = Vec::new();
        for a in apps {
            if let Entry::Vacant(place) = known.entry(a.exe.to_lowercase()) {
                place.insert(None);
                new.push(a.clone());
            }
        }
        drop(known);
        if !new.is_empty() {
            icons::look_for(new);
        }
    }

    pub fn take(&self, found: Vec<(String, Option<Icon>)>) {
        let mut known = self.known.borrow_mut();
        for (exe, icon) in found {
            // The window may have closed since.
            if let Some(place) = known.get_mut(&exe) {
                *place = icon.map(|i| i.picture());
            }
        }
    }

    pub fn of(&self, exe: &str) -> Option<Image> {
        self.known.borrow().get(&exe.to_lowercase()).cloned().flatten()
    }

    pub fn forget(&self) {
        self.known.take();
    }
}
