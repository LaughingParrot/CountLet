//! The quick panel, the menu of the tray icon and the settings window. Each page takes care of itself; `App` lists them for `Dialogs`.

pub mod addresses;
pub mod around;
pub mod alerts;
pub mod browser;
pub mod calls;
pub mod care;
pub mod chats;
pub mod clicks;
pub mod clip;
pub mod data;
pub mod dialogs;
pub mod failures;
pub mod focus;
pub mod freeze;
pub mod help;
pub mod lines;
pub mod looks;
pub mod picking;
pub mod notes;
pub mod places;
pub mod questions;
pub mod quiet;
pub mod icons;
pub mod ring;
pub mod rings;
pub mod rules;
pub mod shortcuts;
pub mod sleep;
pub mod snap_apps;
pub mod timer;
pub mod tour;
pub mod typing;
pub mod updates;
pub mod usage;

use crate::{parts::views::Views, usage::Report, win::clock, Live};
use countlet_core::settings::Pause;
use countlet_core::status::{pause_text, until_text};
use slint::{ModelRc, SharedString, VecModel};

/// The two windows that show pages. The menu of the tray icon only shows how things are.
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

    /// Whether the settings window has to stay for now, because this page has asked the user something first.
    fn holds(&self) -> bool {
        false
    }

    /// The window has closed. What was half done ends here.
    fn leave(&self, _: Place) {}
}

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;

/// The choices of a pause: an hour, until CountLet starts again, a quarter of an hour, or no pause.
fn pause_until(choice: i32) -> Option<Pause> {
    match choice {
        1 => Some(Pause::Until(clock::utc() + HOUR)),
        2 => Some(Pause::Restart),
        3 => Some(Pause::Until(clock::utc() + 15 * MINUTE)),
        _ => None,
    }
}

/// A pause of one's own length. Nothing for none.
fn pause_for(long: (i32, i32)) -> Option<Pause> {
    pause_length(long).map(|ms| Pause::Until(clock::utc() + ms))
}

/// The longest pause of one's own, a minute short of a day, so that its end is one time of the clock.
const LONGEST_PAUSE: i64 = 24 * HOUR - MINUTE;

/// How long a pause of so many hours and minutes lasts. Nothing for none.
fn pause_length((h, m): (i32, i32)) -> Option<i64> {
    let ms = (i64::from(h.max(0)) * 60 + i64::from(m.max(0))) * MINUTE;
    (ms > 0).then_some(ms.min(LONGEST_PAUSE))
}

/// "Until 7:45 PM", or what to do.
fn pause_end(h: i32, m: i32) -> SharedString {
    let end = pause_length((h, m)).map(|ms| until_text(ms as u64 / 1000, clock::secs_of_day()));
    end.map_or("Enter a time".into(), |t| capital(&t))
}

fn capital(text: &str) -> SharedString {
    text.replacen('u', "U", 1).into()
}

/// "Until 7:45 PM" or "Until restart". Nothing if there is no pause.
fn paused_until(p: Option<Pause>) -> SharedString {
    let now = clock::utc();
    p.filter(|p| p.lasts(now)).map(|p| capital(&pause_text(p, now, clock::secs_of_day()))).unwrap_or_default()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pause_of_any_length_up_to_a_day() {
        assert_eq!(pause_length((0, 0)), None);
        assert_eq!(pause_length((-5, -1)), None);
        assert_eq!(pause_length((1, 30)), Some(HOUR * 3 / 2));
        assert_eq!(pause_length((0, 90)), Some(HOUR * 3 / 2));
        assert_eq!((pause_length((24, 0)), pause_length((i32::MAX, i32::MAX))), (Some(LONGEST_PAUSE), Some(LONGEST_PAUSE)));
        assert_eq!(pause_end(0, 0), "Enter a time");
        assert!(pause_end(2, 0).starts_with("Until "));
    }
}
