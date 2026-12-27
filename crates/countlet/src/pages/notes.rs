//! The small i beside a setting: what CountLet gets for it, and what it never does. Looking at a picture is allowed only
//! from such a note.

use super::Page;
use crate::{parts::views::Views, signal::Me, widget::snap::Snap, Live, PrivacyNote};
use countlet_core::{
    finding::Finding,
    privacy::{Badge, Topic},
};
use slint::{ModelRc, SharedString, VecModel};
use std::{cell::RefCell, rc::Rc};

pub struct NotesPage {
    me: Me<NotesPage>,
    views: Rc<Views>,
    snap: Rc<Snap>,
    /// What the user wants to do, for which the open note asks.
    asked: RefCell<Option<Box<dyn Fn()>>>,
}

/// In the order of the list in the settings.
const FINDINGS: [Finding; 4] = [Finding::WithPositions, Finding::AskOnly, Finding::ByHand, Finding::WithPicture];

pub fn place_of(f: Finding) -> i32 {
    FINDINGS.iter().position(|x| *x == f).map_or(0, |i| i as i32)
}

fn lines(all: &[&str]) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(all.iter().map(|l| SharedString::from(*l)).collect::<Vec<_>>()))
}

fn row(t: Topic, action: &str) -> PrivacyNote {
    let n = t.note();
    PrivacyNote {
        kind: t as i32,
        title: n.title.into(),
        badge: n.badge.map_or("", Badge::name).into(),
        warns: n.badge == Some(Badge::Experimental),
        gets: lines(n.gets),
        never: lines(n.never),
        more: n.good_to_know.into(),
        action: action.into(),
    }
}

impl NotesPage {
    pub fn new(views: Rc<Views>, snap: Rc<Snap>) -> Rc<Self> {
        Rc::new_cyclic(|me| NotesPage { me: Me::new(me), views, snap, asked: RefCell::default() })
    }

    /// Shows how looking at a picture works, and goes on only if the user agrees.
    pub fn ask_for_pictures(&self, then: impl Fn() + 'static) {
        self.open(Topic::Picture, "Use pictures");
        self.asked.replace(Some(Box::new(then)));
    }

    fn open(&self, t: Topic, action: &str) {
        self.asked.take();
        self.views.each(|l| {
            l.set_note(row(t, action));
            l.set_explaining(true);
        });
    }

    fn close(&self, agreed: bool) {
        self.views.each(|l| l.set_explaining(false));
        if let Some(then) = self.asked.take().filter(|_| agreed) {
            then();
        }
    }

    fn choose(&self, i: i32) {
        match crate::lists::at(&FINDINGS, i) {
            Some(Finding::WithPicture) if !self.snap.finds_with_picture() => {
                let snap = self.snap.clone();
                self.ask_for_pictures(move || snap.set_finding(Finding::WithPicture));
            }
            Some(f) => self.snap.set_finding(f),
            None => {}
        }
    }
}

impl Page for NotesPage {
    fn connect(&self, l: &Live<'_>) {
        l.on_explain(self.me.link(|p, i| {
            if let Some(t) = Topic::from_number(i) {
                p.open(t, "");
            }
        }));
        l.on_explained(self.me.link(NotesPage::close));
        l.on_set_finding(self.me.link(NotesPage::choose));
    }

    fn fill(&self, _: &Views) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_choices_are_the_first_notes() {
        for (i, f) in FINDINGS.into_iter().enumerate() {
            assert_eq!(place_of(f), i as i32);
        }
        assert_eq!([Topic::AskAndPositions, Topic::AskOnly, Topic::ByHand, Topic::Picture].map(|t| t as i32), [0, 1, 2, 3]);
    }
}
