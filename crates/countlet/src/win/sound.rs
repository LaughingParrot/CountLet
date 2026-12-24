//! Alert sounds from the Windows sound folder.

use crate::diag;
use countlet_core::{health::Problem, settings::{Settings, OWN_SOUND}};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    time::Duration,
};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{Foundation::GetLastError, Media::Audio::*},
};

thread_local!(static STOP: RefCell<slint::Timer> = RefCell::new(slint::Timer::default()));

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

/// The chosen sound, or the default one when the chosen one is gone.
fn find(folder: &Path, file: &str) -> Option<PathBuf> {
    // Only a plain file name is accepted, so the settings file cannot point outside the folder.
    let plain = Path::new(file).file_name().is_some_and(|n| n == file);
    let chosen = plain.then(|| file.to_string());
    let sounds = chosen.into_iter().chain(Settings::default().alert_sound);
    sounds.map(|f| folder.join(f)).find(|p| p.is_file())
}

/// Repeats a short sound and cuts a long one. Without any sound file, Windows plays its own.
/// `own` is the copy of the user's own sound.
pub fn play_for(file: &str, own: &Path, length: Duration) {
    pretend!(|d| d.play(file, length));
    let own = Some(own.to_path_buf()).filter(|p| file == OWN_SOUND && p.is_file());
    let started = own.or_else(|| find(&folder(), file)).is_some_and(|path| {
        let path = HSTRING::from(path.as_os_str());
        unsafe { PlaySoundW(&path, None, SND_ASYNC | SND_LOOP | SND_FILENAME | SND_NODEFAULT) }.as_bool()
    });
    if started {
        diag::works(Problem::SoundPlay);
    } else {
        diag::failed(Problem::SoundPlay, unsafe { GetLastError() }.0);
        let _ = unsafe { PlaySoundW(w!("SystemAsterisk"), None, SND_ASYNC | SND_ALIAS) };
    }
    STOP.with_borrow(|t| t.start(slint::TimerMode::SingleShot, length, stop));
}

pub fn stop() {
    pretend!(|d| drop(d.sound.take()));
    unsafe {
        let _ = PlaySoundW(PCWSTR::null(), None, SND_FLAGS(0));
    }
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
    fn the_default_sound_is_on_this_computer_and_fits_the_alert() {
        let s = countlet_core::settings::Settings::default();
        let file = s.alert_sound.unwrap();
        assert!(list().iter().any(|(name, _)| *name == file), "{file}");
        // Played once: a wave file says its bytes per second at offset 28.
        let wave = std::fs::read(folder().join(&file)).unwrap();
        let rate = u32::from_le_bytes(wave[28..32].try_into().unwrap());
        let length = wave.len() as f32 / rate as f32;
        assert!(length > 1.0 && length < f32::from(s.alert_secs) + 0.1, "{length}");
    }

    #[test]
    fn a_missing_sound_is_replaced() {
        let name = |file: &str| find(&folder(), file).map(|p| p.file_name().unwrap().to_str().unwrap().to_string());
        let default = countlet_core::settings::Settings::default().alert_sound;
        assert_eq!(name("Alarm01.wav").as_deref(), Some("Alarm01.wav"));
        // Gone, empty, a folder, or outside the Windows sound folder.
        for bad in ["gone.wav", "", ".", "..", "..\\win.ini", "C:\\Windows\\win.ini", "a\0b.wav"] {
            assert_eq!(name(bad), default, "{bad:?}");
        }
        assert_eq!(find(&folder().join("no such folder"), "Alarm01.wav"), None);
    }

    #[test]
    fn lists_alarms_first_and_only_sounds() {
        let names = ["tada.wav", "Ring02.wav", "desktop.ini", "Alarm10.wav", "Alarm02.wav"].map(String::from);
        let got: Vec<_> = order(names.into()).into_iter().map(|(_, l)| l).collect();
        assert_eq!(got, ["Alarm 2", "Alarm 10", "Ring 2", "tada"]);
    }
}
