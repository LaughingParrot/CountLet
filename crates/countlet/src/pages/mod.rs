//! The quick panel and the settings window. Each page takes care of itself; `App` lists them for `Dialogs`.

pub mod care;
pub mod clicks;
pub mod clip;
pub mod dialogs;
pub mod failures;
pub mod help;
pub mod looks;
pub mod picking;
pub mod places;
pub mod questions;
pub mod rings;
pub mod rules;
pub mod shortcuts;
pub mod sleep;
pub mod sound;
pub mod timer;
pub mod usage;

use crate::{parts::views::Views, usage::Report, win::clock, Live};
use slint::{ModelRc, SharedString, VecModel};

/// The two windows that show pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Panel,
    Settings,
}

pub trait Page {
    /// Tells a new window what to do when the user changes something.
    fn connect(&self, l: &Live<'_>);

    /// Shows how things are now.
    fn fill(&self, views: &Views);

    /// Something came from usage tracking. All pages are filled afterwards.
    fn news(&self, _: &Report) {}

    /// The window is about to open.
    fn enter(&self, _: Place) {}

    /// The window has closed. What was half done ends here.
    fn leave(&self, _: Place) {}
}

const HOUR: i64 = 3_600_000;

/// The choices of a pause: an hour, until midnight, or no pause.
fn pause_until(choice: i32) -> Option<i64> {
    match choice {
        1 => Some(clock::utc() + HOUR),
        2 => Some(clock::next_day()),
        _ => None,
    }
}

/// What was typed in the boxes as seconds.
fn typed_secs((h, m, s): (i32, i32, i32)) -> u32 {
    let part = |n: i32, unit: u32| n.max(0) as u32 * unit;
    part(h, 3600) + part(m, 60) + part(s, 1)
}

/// Hours, minutes and seconds for the boxes.
fn boxes(secs: u32) -> (i32, i32, i32) {
    let secs = secs as i32;
    (secs / 3600, secs / 60 % 60, secs % 60)
}

fn strings(all: impl IntoIterator<Item = String>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(all.into_iter().map(Into::into).collect::<Vec<SharedString>>()))
}
