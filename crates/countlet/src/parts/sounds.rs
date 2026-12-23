//! The alert sounds: the list to choose from, and listening to one.

use crate::{
    signal::Signal,
    win::{own_sound, sound},
};
use countlet_core::settings::OWN_SOUND;
use slint::{ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    time::Duration,
};
use windows::Win32::Foundation::HWND;

pub struct Sounds {
    /// Where the copy of the user's own sound is kept.
    own: PathBuf,
    /// File names with the names to show.
    all: RefCell<Vec<(String, String)>>,
    previewing: Cell<bool>,
    preview_end: Timer,
    /// The window for choosing a file is open, or its file is being read.
    choosing: Cell<bool>,
    /// Whether one is being listened to has changed.
    pub preview_change: Signal,
}

impl Sounds {
    pub fn new(own: PathBuf) -> Self {
        Sounds {
            own,
            all: RefCell::default(),
            previewing: Cell::new(false),
            preview_end: Timer::default(),
            choosing: Cell::new(false),
            preview_change: Signal::default(),
        }
    }

    /// The user's own sound first, if there is one, then those of Windows.
    pub fn list(&self, own: Option<String>) {
        let own = own.map(|name| (OWN_SOUND.to_string(), name));
        self.all.replace(own.into_iter().chain(sound::list()).collect());
    }

    /// As the list in the window shows them, with "None" at the top.
    pub fn names(&self) -> ModelRc<SharedString> {
        let all = self.all.borrow();
        let names = std::iter::once("None".into()).chain(all.iter().map(|(_, n)| n.into()));
        ModelRc::new(VecModel::from(names.collect::<Vec<SharedString>>()))
    }

    /// The place of a sound in that list, or -1.
    pub fn place_of(&self, file: Option<&str>) -> i32 {
        let Some(file) = file else { return 0 };
        self.all.borrow().iter().position(|(f, _)| f == file).map_or(-1, |i| i as i32 + 1)
    }

    /// The file at a place in that list.
    pub fn file_at(&self, place: i32) -> Option<String> {
        let i = usize::try_from(place).ok()?.checked_sub(1)?;
        self.all.borrow().get(i).map(|(f, _)| f.clone())
    }

    /// Lets the user choose a file.
    pub fn choose_own(&self, owner: HWND) {
        self.choosing.set(own_sound::choose(owner, self.own.clone()));
    }

    pub fn is_choosing(&self) -> bool {
        self.choosing.get()
    }

    pub fn chosen(&self) {
        self.choosing.set(false);
    }

    /// The alert itself.
    pub fn ring(&self, file: &str, length: Duration) {
        sound::play_for(file, &self.own, length);
    }

    /// Plays one as long as the alert would. `over` runs at the end.
    pub fn preview(&self, file: &str, length: Duration, over: impl Fn() + 'static) {
        self.ring(file, length);
        self.preview_end.start(TimerMode::SingleShot, length, over);
        self.previewing.set(true);
        self.preview_change.send(());
    }

    pub fn is_previewing(&self) -> bool {
        self.previewing.get()
    }

    /// Stops the alert and any preview.
    pub fn silence(&self) {
        sound::stop();
        self.preview_end.stop();
        self.previewing.set(false);
        self.preview_change.send(());
    }

    /// A real alert that is sounding goes on.
    pub fn end_preview(&self) {
        if self.is_previewing() {
            self.silence();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_in_the_list_and_files_belong_together() {
        let s = Sounds::new(PathBuf::new());
        s.list(Some("Bell".into()));
        assert_eq!((s.place_of(None), s.file_at(0)), (0, None));
        assert_eq!((s.place_of(Some(OWN_SOUND)), s.file_at(1)), (1, Some(OWN_SOUND.into())));
        assert_eq!(s.place_of(Some("gone.wav")), -1);
        assert_eq!((s.file_at(-1), s.file_at(i32::MIN), s.file_at(i32::MAX)), (None, None, None));
        s.list(None);
        assert_eq!(s.place_of(Some(OWN_SOUND)), -1);
    }
}
