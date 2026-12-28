//! Everything that talks to Windows.

/// In the tests of the whole app, `win::pretend` answers instead of Windows. Otherwise this is nothing.
macro_rules! pretend {
    (|$d:ident| $answer:expr) => {
        #[cfg(test)]
        if let Some($d) = $crate::win::pretend::here() {
            return $answer;
        }
    };
    // Windows is still asked as well.
    (also |$d:ident| $note:expr) => {
        #[cfg(test)]
        if let Some($d) = $crate::win::pretend::here() {
            $note;
        }
    };
}

pub mod ask;
pub mod audible;
pub mod bars;
pub mod call;
pub mod browsers;
pub mod calm;
pub mod camera;
pub mod choose;
pub mod clipboard;
pub mod clock;
pub mod com;
pub mod crash;
pub mod dialog;
pub mod follow;
pub mod games;
pub mod glimpse;
pub mod gray;
pub mod group;
pub mod hotkeys;
pub mod hub;
pub mod icons;
pub mod leave;
pub mod link;
pub mod hush;
pub mod input;
pub mod keep_keys;
pub mod media;
pub mod own_sound;
pub mod positions;
#[cfg(test)]
pub mod pretend;
pub mod program;
pub mod quiet;
pub mod reader;
pub mod rights;
pub mod screens;
pub mod shell;
pub mod single;
pub mod sound;
pub mod sqlite;
pub mod startup;
pub mod steady;
pub mod theme;
pub mod toast;
pub mod tray;
pub mod update;
pub mod window;
