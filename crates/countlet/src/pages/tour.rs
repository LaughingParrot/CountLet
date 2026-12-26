//! The tour of what CountLet can do. It opens by itself once, and changes nothing.

use super::{Page, Place};
use crate::{
    parts::{saved::Saved, views::Views},
    Live, TourKind,
};
use countlet_core::settings::Tour;
use std::{cell::Cell, rc::Rc};

pub struct TourPage {
    saved: Rc<Saved>,
    /// What the window that opens now begins with.
    now: Cell<Tour>,
}

impl TourPage {
    pub fn new(saved: Rc<Saved>) -> Rc<Self> {
        Rc::new(TourPage { saved, now: Cell::new(Tour::Seen) })
    }

    /// Somebody opens CountLet for the first time.
    pub fn is_wanted(&self) -> bool {
        self.saved.settings().borrow().tour == Tour::Welcome
    }
}

impl Page for TourPage {
    fn enter(&self, at: Place) {
        let tour = self.saved.settings().borrow().tour;
        if at == Place::Settings && tour != Tour::Seen {
            self.now.set(tour);
            // Also if it is closed at once. Nobody is asked twice.
            self.saved.set(|s| s.tour = Tour::Seen);
        }
    }

    fn connect(&self, l: &Live<'_>) {
        match self.now.replace(Tour::Seen) {
            Tour::Welcome => l.set_tour(TourKind::Whole),
            Tour::News => l.set_tour(TourKind::News),
            Tour::Seen => {}
        }
    }

    fn fill(&self, _: &Views) {}
}
