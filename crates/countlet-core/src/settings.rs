//! The user's choices, and the file that keeps them.

use crate::{clicks::ClickSetup, engine::Mode, hotkey::Hotkey};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io, path::Path};

/// 99:59:59
pub const MAX_DURATION_SECS: u32 = 359_999;
pub const MAX_ALERT_SECS: u8 = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Command {
    StartPause,
    Stop,
    Restart,
    SwitchShape,
}

impl Command {
    pub const ALL: [Command; 4] = [Command::StartPause, Command::Stop, Command::Restart, Command::SwitchShape];

    fn default_key(self) -> Hotkey {
        Hotkey::ctrl_alt(match self {
            Command::StartPause => 0x20,
            Command::Stop => b'S'.into(),
            Command::Restart => b'R'.into(),
            Command::SwitchShape => b'M'.into(),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shape {
    Pill,
    Disc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Theme {
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub mode: Mode,
    pub duration_secs: u32,
    pub shape: Shape,
    pub theme: Theme,
    pub launch_at_startup: bool,
    /// A file name in the Windows sound folder. `None` is silent.
    pub alert_sound: Option<String>,
    pub alert_secs: u8,
    /// `None` means the user cleared that shortcut.
    pub shortcuts: BTreeMap<Command, Option<Hotkey>>,
    pub clicks: ClickSetup,
    /// Top left of the visible shape, in physical pixels.
    pub position: Option<(i32, i32)>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            mode: Mode::Timer,
            duration_secs: 25 * 60,
            shape: Shape::Pill,
            theme: Theme::System,
            launch_at_startup: false,
            alert_sound: Some("Alarm01.wav".into()),
            alert_secs: 2,
            shortcuts: Command::ALL.iter().map(|c| (*c, Some(c.default_key()))).collect(),
            clicks: ClickSetup::default(),
            position: None,
        }
    }
}

impl Settings {
    /// The flag is true when a damaged file was set aside and defaults are in use.
    pub fn load(path: &Path) -> (Settings, bool) {
        let Ok(text) = fs::read_to_string(path) else {
            return (Settings::default(), false);
        };
        let Ok(mut s) = serde_json::from_str::<Settings>(&text) else {
            let _ = fs::rename(path, path.with_file_name("settings.damaged.json"));
            return (Settings::default(), true);
        };
        s.duration_secs = s.duration_secs.clamp(1, MAX_DURATION_SECS);
        s.alert_secs = s.alert_secs.clamp(1, MAX_ALERT_SECS);
        for c in Command::ALL {
            s.shortcuts.entry(c).or_insert(Some(c.default_key()));
        }
        (s, false)
    }

    /// Writes beside the old file first, so a crash cannot leave half a file.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let new = path.with_extension("new");
        fs::write(&new, serde_json::to_string_pretty(self)?)?;
        fs::rename(new, path)
    }

    pub fn same_shortcut(&self, h: Hotkey, except: Command) -> Option<Command> {
        self.shortcuts.iter().find(|(c, k)| **c != except && **k == Some(h)).map(|(c, _)| *c)
    }
}

pub fn duration_from_parts(h: u32, m: u32, s: u32) -> u32 {
    let total = u64::from(h) * 3600 + u64::from(m) * 60 + u64::from(s);
    total.clamp(1, MAX_DURATION_SECS.into()) as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clicks::{Click, ClickAction, Column};
    use std::path::PathBuf;

    fn file(name: &str, text: Option<&str>) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("countlet-test-{}-{name}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        if let Some(t) = text {
            fs::write(dir.join("settings.json"), t).unwrap();
        }
        dir.join("settings.json")
    }

    #[test]
    fn defaults() {
        let s = Settings::default();
        assert_eq!((s.mode, s.duration_secs, s.shape, s.theme), (Mode::Timer, 1500, Shape::Pill, Theme::System));
        assert_eq!(
            (s.launch_at_startup, s.alert_sound.as_deref(), s.alert_secs, s.position),
            (false, Some("Alarm01.wav"), 2, None)
        );
        let keys: Vec<_> = Command::ALL.iter().map(|c| s.shortcuts[c].unwrap().labels().join("+")).collect();
        assert_eq!(keys, ["Ctrl+Alt+Space", "Ctrl+Alt+S", "Ctrl+Alt+R", "Ctrl+Alt+M"]);
    }

    #[test]
    fn round_trip() {
        let path = file("round", None).with_file_name("new-folder").join("settings.json");
        let mut s = Settings {
            mode: Mode::Stopwatch,
            duration_secs: 90,
            alert_sound: None,
            position: Some((-5, 7)),
            ..Default::default()
        };
        s.shortcuts.insert(Command::Stop, None);
        s.clicks.all.set(Click::Ctrl, Column::Ready, ClickAction::SwitchShape);
        s.save(&path).unwrap();
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path), (s, false));
    }

    #[test]
    fn missing_and_old_files() {
        assert_eq!(Settings::load(&file("missing", None)), (Settings::default(), false));
        let (s, damaged) = Settings::load(&file("old", Some(r#"{"duration_secs":60,"shortcuts":{"Stop":null}}"#)));
        assert!(!damaged);
        assert_eq!(s.duration_secs, 60);
        assert_eq!(s.shortcuts[&Command::Stop], None);
        assert_eq!(s.shortcuts[&Command::Restart], Settings::default().shortcuts[&Command::Restart]);
    }

    #[test]
    fn damaged_file() {
        let path = file("damaged", Some("{oops"));
        assert_eq!(Settings::load(&path), (Settings::default(), true));
        assert!(!path.exists());
        assert_eq!(fs::read_to_string(path.with_file_name("settings.damaged.json")).unwrap(), "{oops");
    }

    #[test]
    fn limits() {
        for (json, secs, alert) in [
            (r#"{"duration_secs":0,"alert_secs":0}"#, 1, 1),
            (r#"{"duration_secs":400000,"alert_secs":99}"#, 359_999, 30),
        ] {
            let (s, _) = Settings::load(&file("limits", Some(json)));
            assert_eq!((s.duration_secs, s.alert_secs), (secs, alert));
        }
    }

    #[test]
    fn parts() {
        for ((h, m, s), want) in [
            ((0, 0, 0), 1),
            ((0, 25, 0), 1500),
            ((99, 59, 59), 359_999),
            ((0, 90, 0), 5400),
            ((4_000_000, 0, 0), 359_999),
        ] {
            assert_eq!(duration_from_parts(h, m, s), want);
        }
    }

    #[test]
    fn finds_a_repeated_shortcut() {
        let s = Settings::default();
        let stop = s.shortcuts[&Command::Stop].unwrap();
        assert_eq!(s.same_shortcut(stop, Command::Restart), Some(Command::Stop));
        assert_eq!(s.same_shortcut(stop, Command::Stop), None);
    }
}
