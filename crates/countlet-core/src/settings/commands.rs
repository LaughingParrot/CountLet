//! What a shortcut can do, and which keys do it at first.

use crate::hotkey::Hotkey;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Command {
    StartPause,
    Stop,
    Restart,
    SwitchShape,
    Follow,
}

impl Command {
    pub const ALL: [Command; 5] =
        [Command::StartPause, Command::Stop, Command::Restart, Command::SwitchShape, Command::Follow];

    pub fn name(self) -> &'static str {
        match self {
            Command::StartPause => "Start / Pause",
            Command::Stop => "Stop",
            Command::Restart => "Restart",
            Command::SwitchShape => "Switch shape",
            Command::Follow => "Follow active window",
        }
    }

    pub fn detail(self) -> &'static str {
        match self {
            Command::StartPause => "Start, pause or resume",
            Command::Stop => "Stop and reset",
            Command::Restart => "Start over from the beginning",
            Command::SwitchShape => "Switch between the pill and disc",
            Command::Follow => "Turn Follow active window on or off",
        }
    }

    /// Alt and a number, which one hand reaches.
    pub fn default_key(self) -> Option<Hotkey> {
        let key = match self {
            Command::StartPause => b'1',
            Command::Restart => b'2',
            Command::Stop => b'3',
            Command::SwitchShape => b'4',
            Command::Follow => b'5',
        };
        Some(Hotkey { ctrl: false, alt: true, shift: false, win: false, key: key.into() })
    }
}

/// The defaults of earlier versions, each with Ctrl+Alt+Shift.
pub(super) fn first_shortcuts() -> BTreeMap<Command, Option<Hotkey>> {
    let keys = [0x20, 0x08, b'B'.into(), b'P'.into(), b'F'.into()];
    Command::ALL.into_iter().zip(keys.map(|key| Some(Hotkey { shift: true, ..Hotkey::ctrl_alt(key) }))).collect()
}

/// The defaults of 1.0 and 1.1: Alt+Shift with Space and Backspace, and none for the others.
pub(crate) fn second_shortcuts() -> BTreeMap<Command, Option<Hotkey>> {
    let key = |key| Some(Hotkey { ctrl: false, alt: true, shift: true, win: false, key });
    Command::ALL.into_iter().zip([key(0x20), key(0x08), None, None, None]).collect()
}

/// What a key press means while a new shortcut is being recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recorded {
    /// Only Ctrl, Alt, Shift or Win so far.
    Waiting,
    Cancel,
    Clear,
    Refuse(String),
    Accept(Hotkey),
}

impl Recorded {
    /// What this key means while a shortcut is recorded.
    pub fn of(h: Hotkey) -> Recorded {
        const ESCAPE: u16 = 0x1B;
        const BACKSPACE: u16 = 0x08;
        let plain = !(h.ctrl || h.alt || h.shift || h.win);
        match h.key {
            0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5 => Recorded::Waiting,
            ESCAPE if plain => Recorded::Cancel,
            BACKSPACE if plain => Recorded::Clear,
            _ if !(h.ctrl || h.alt || h.win) => Recorded::Refuse("Add Ctrl, Alt or Win".into()),
            _ if !h.is_allowed() => Recorded::Refuse("This key can't be used".into()),
            _ => Recorded::Accept(h),
        }
    }
}
