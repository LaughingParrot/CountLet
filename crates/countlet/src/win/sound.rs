//! Plays the sounds of the alerts: CountLet's own, those of Windows, and the user's files.

use crate::diag;
use countlet_core::{health::Problem, settings::OWN_SOUND, tones::Tone, wave::Wave};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    time::Duration,
};
use windows::{
    core::PCWSTR,
    Win32::{Foundation::GetLastError, Media::Audio::*},
};

thread_local! {
    static STOP: slint::Timer = slint::Timer::default();
    /// Windows reads from it as long as it plays.
    static PLAYING: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// The sound card is a little behind.
const AFTER: Duration = Duration::from_millis(300);

fn folder() -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("Media")
}

/// File names with the label to show, alarms and ringtones first.
pub fn list() -> Vec<(String, String)> {
    let files = std::fs::read_dir(folder()).into_iter().flatten().flatten();
    order(files.filter_map(|f| f.file_name().into_string().ok()).collect())
}

fn order(names: Vec<String>) -> Vec<(String, String)> {
    let mut sounds: Vec<_> = names.into_iter().filter(|n| n.to_lowercase().ends_with(".wav")).collect();
    let group = |n: &str| {
        if n.starts_with("Alarm") {
            0
        } else if n.starts_with("Ring") {
            1
        } else {
            2
        }
    };
    sounds.sort_by_cached_key(|n| (group(n), n.to_lowercase()));
    sounds.into_iter().map(|n| (label(&n), n)).map(|(l, n)| (n, l)).collect()
}

/// "Alarm01.wav" reads as "Alarm 1".
pub fn label(file: &str) -> String {
    let name = file.rsplit_once('.').map_or(file, |(n, _)| n);
    let word = name.trim_end_matches(|c: char| c.is_ascii_digit());
    match name[word.len()..].parse::<u32>() {
        Ok(n) if !word.is_empty() && !word.ends_with(' ') => format!("{word} {n}"),
        _ => name.to_string(),
    }
}

/// The sound with this name. One that is gone is replaced by the first of CountLet's own.
/// `own` is the copy of the user's own sound.
fn wave_of(sound: &str, own: &Path) -> Wave {
    if let Some(t) = Tone::find(sound) {
        return t.wave();
    }
    // Only a plain file name is accepted, so the settings file cannot point outside the folder.
    let plain = || Path::new(sound).file_name().filter(|n| *n == sound).map(|n| folder().join(n));
    let file = if sound == OWN_SOUND { Some(own.to_path_buf()) } else { plain() };
    let read = file.and_then(|f| std::fs::read(f).ok()).and_then(|bytes| Wave::read(&bytes));
    read.unwrap_or_else(|| Tone::ALL[0].wave())
}

/// How long a sound goes on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Long {
    /// Once, but no longer than this.
    Once(Duration),
    /// Again and again for as long as this.
    Repeated(Duration),
}

/// Plays it in place of one that still sounds, and tells how long it will take.
pub fn play(sound: &str, own: &Path, long: Long, volume: u8) -> Duration {
    pretend!(|d| {
        let (Long::Once(time) | Long::Repeated(time)) = long;
        d.play(sound, time);
        time
    });
    if volume == 0 {
        stop();
        return Duration::ZERO;
    }
    let wave = wave_of(sound, own).at_volume(volume);
    // Windows itself plays it again, so that a long time needs no long memory.
    let (wave, time, again) = match long {
        Long::Once(most) => (wave.up_to(most), None, SND_FLAGS(0)),
        Long::Repeated(time) if wave.length() < time => (wave, Some(time), SND_LOOP),
        Long::Repeated(time) => (wave.up_to(time), None, SND_FLAGS(0)),
    };
    let time = time.unwrap_or_else(|| wave.length() + AFTER);
    stop();
    let started = PLAYING.with_borrow_mut(|p| {
        *p = wave.to_file();
        unsafe { PlaySoundW(PCWSTR(p.as_ptr().cast()), None, SND_ASYNC | SND_MEMORY | SND_NODEFAULT | again) }.as_bool()
    });
    if started {
        diag::works(Problem::SoundPlay);
    } else {
        diag::failed(Problem::SoundPlay, unsafe { GetLastError() }.0);
    }
    // Also gives the memory back.
    STOP.with(|t| t.start(slint::TimerMode::SingleShot, time, stop));
    time
}

pub fn stop() {
    pretend!(|d| drop(d.sound.take()));
    // Returns only once nothing reads the memory any more.
    unsafe {
        let _ = PlaySoundW(PCWSTR::null(), None, SND_FLAGS(0));
    }
    PLAYING.take();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_readable() {
        assert_eq!(label("Alarm01.wav"), "Alarm 1");
        assert_eq!(label("Ring10.wav"), "Ring 10");
        assert_eq!(label("Windows Notify.wav"), "Windows Notify");
    }

    #[test]
    fn every_sound_of_windows_can_be_read() {
        let all = list();
        assert!(!all.is_empty());
        for (file, _) in all {
            let bytes = std::fs::read(folder().join(&file)).unwrap();
            assert!(Wave::read(&bytes).is_some_and(|w| w.length() > Duration::from_millis(20)), "{file}");
        }
    }

    #[test]
    fn a_missing_sound_is_replaced() {
        let (first, nowhere) = (Tone::ALL[0].wave(), Path::new("no such folder\\own.wav"));
        assert_ne!(wave_of("Alarm01.wav", nowhere), first);
        assert_ne!(wave_of(Tone::ALL[1].id(), nowhere), first);
        // Gone, empty, a folder, or outside the Windows sound folder.
        for bad in ["gone.wav", "", ".", "..", "..\\win.ini", "C:\\Windows\\win.ini", "a\0b.wav", OWN_SOUND] {
            assert_eq!(wave_of(bad, nowhere), first, "{bad:?}");
        }
    }

    #[test]
    fn lists_alarms_first_and_only_sounds() {
        let names = ["tada.wav", "Ring02.wav", "desktop.ini", "Alarm10.wav", "Alarm02.wav"].map(String::from);
        let got: Vec<_> = order(names.into()).into_iter().map(|(_, l)| l).collect();
        assert_eq!(got, ["Alarm 2", "Alarm 10", "Ring 2", "tada"]);
    }
}
