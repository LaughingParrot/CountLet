//! A keyboard shortcut, stored with Windows key codes.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub key: u16,
}

impl Hotkey {
    pub const fn ctrl_alt(key: u16) -> Self {
        Hotkey { ctrl: true, alt: true, shift: false, win: false, key }
    }

    pub fn labels(&self) -> Vec<String> {
        let held = [(self.ctrl, "Ctrl"), (self.alt, "Alt"), (self.shift, "Shift"), (self.win, "Win")];
        let mut out: Vec<String> = held.iter().filter(|h| h.0).map(|h| h.1.to_string()).collect();
        out.push(key_name(self.key).unwrap_or_else(|| format!("Key {}", self.key)));
        out
    }

    /// Shift alone is refused because it would take over normal typing.
    pub fn is_allowed(&self) -> bool {
        (self.ctrl || self.alt || self.win) && key_name(self.key).is_some()
    }
}

/// `None` for keys that cannot be the main key of a shortcut, such as Ctrl itself.
fn key_name(key: u16) -> Option<String> {
    let fixed = match key {
        0x20 => "Space",
        0x08 => "Backspace",
        0x09 => "Tab",
        0x0D => "Enter",
        0x21 => "Page Up",
        0x22 => "Page Down",
        0x23 => "End",
        0x24 => "Home",
        0x25 => "Left",
        0x26 => "Up",
        0x27 => "Right",
        0x28 => "Down",
        0x2D => "Insert",
        0x2E => "Delete",
        0xBA => ";",
        0xBB => "=",
        0xBC => ",",
        0xBD => "-",
        0xBE => ".",
        0xBF => "/",
        0xC0 => "`",
        0xDB => "[",
        0xDC => "\\",
        0xDD => "]",
        0xDE => "'",
        0x30..=0x39 | 0x41..=0x5A => return Some(char::from(key as u8).to_string()),
        0x60..=0x69 => return Some(format!("Num {}", key - 0x60)),
        0x70..=0x87 => return Some(format!("F{}", key - 0x6F)),
        _ => return None,
    };
    Some(fixed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hk(ctrl: bool, alt: bool, shift: bool, key: u16) -> Hotkey {
        Hotkey { ctrl, alt, shift, win: false, key }
    }

    #[test]
    fn labels_read_like_the_keyboard() {
        assert_eq!(hk(true, true, false, 0x20).labels(), ["Ctrl", "Alt", "Space"]);
        assert_eq!(hk(true, false, true, 0x53).labels(), ["Ctrl", "Shift", "S"]);
        assert_eq!(hk(false, true, false, 0x7A).labels(), ["Alt", "F11"]);
        assert_eq!(hk(false, true, false, 0x35).labels(), ["Alt", "5"]);
    }

    #[test]
    fn needs_a_modifier_and_a_real_key() {
        assert!(hk(true, false, false, 0x53).is_allowed());
        assert!(!hk(false, false, false, 0x53).is_allowed());
        assert!(!hk(false, false, true, 0x53).is_allowed(), "Shift alone would block typing");
        assert!(!hk(true, false, false, 0x11).is_allowed(), "Ctrl by itself is not a shortcut");
        assert!(!hk(true, false, false, 0).is_allowed());
    }
}
