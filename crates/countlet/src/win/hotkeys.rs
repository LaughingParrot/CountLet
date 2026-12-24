//! Shortcuts that work in any app.

use countlet_core::{hotkey::Hotkey, settings::Command};
use std::collections::BTreeMap;
use windows::Win32::{Foundation::HWND, UI::Input::KeyboardAndMouse::*};

/// Another app already uses this shortcut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Taken;

/// Presses arrive at the given window as `WM_HOTKEY` with an id for [`Hotkeys::command`].
pub struct Hotkeys {
    window: Option<HWND>,
    /// The id, the keys, and whether Windows really gave them to CountLet.
    active: BTreeMap<Command, (i32, Hotkey, bool)>,
    next_id: i32,
}

fn register(window: Option<HWND>, id: i32, k: Hotkey) -> bool {
    pretend!(|d| !d.keys_taken.get());
    let mut held = MOD_NOREPEAT;
    for (on, m) in [(k.ctrl, MOD_CONTROL), (k.alt, MOD_ALT), (k.shift, MOD_SHIFT), (k.win, MOD_WIN)] {
        if on {
            held |= m;
        }
    }
    unsafe { RegisterHotKey(window, id, held, k.key.into()) }.is_ok()
}

fn release(window: Option<HWND>, id: i32) {
    let _ = unsafe { UnregisterHotKey(window, id) };
}

/// What is printed on the keys. The signs beside the letters differ from one keyboard layout to another.
pub fn labels(k: Hotkey) -> Vec<String> {
    let mut all = k.labels();
    if (0xBA..=0xDE).contains(&k.key) {
        // The highest bit only tells that the key waits for a letter, as an accent does.
        let sign = unsafe { MapVirtualKeyW(k.key.into(), MAPVK_VK_TO_CHAR) } & 0x7FFF_FFFF;
        if let (Some(sign), Some(last)) = (char::from_u32(sign).filter(|c| *c > ' '), all.last_mut()) {
            *last = sign.to_uppercase().collect();
        }
    }
    all
}

impl Hotkeys {
    pub fn new(window: Option<HWND>) -> Self {
        Hotkeys { window, active: BTreeMap::new(), next_id: 1 }
    }

    /// Takes the new shortcut before giving up the old one, so a failure changes nothing.
    pub fn set(&mut self, c: Command, k: Option<Hotkey>) -> Result<(), Taken> {
        let old = self.active.get(&c).copied();
        if old.map(|o| o.1) == k && old.is_none_or(|o| o.2) {
            return Ok(());
        }
        if let Some(k) = k {
            let id = self.next_id;
            if !register(self.window, id, k) {
                return Err(Taken);
            }
            self.next_id += 1;
            self.active.insert(c, (id, k, true));
        } else {
            self.active.remove(&c);
        }
        if let Some((id, _, true)) = old {
            release(self.window, id);
        }
        Ok(())
    }

    /// Lets the settings page receive the keys while a new shortcut is recorded.
    pub fn pause(&mut self) {
        for (id, _, on) in self.active.values_mut() {
            if std::mem::take(on) {
                release(self.window, *id);
            }
        }
    }

    /// Another app may have taken one meanwhile. It is then not active, and is tried again next time.
    pub fn resume(&mut self) {
        for (id, k, on) in self.active.values_mut() {
            *on = *on || register(self.window, *id, *k);
        }
    }

    pub fn is_active(&self, c: Command) -> bool {
        self.active.get(&c).is_some_and(|a| a.2)
    }

    pub fn command(&self, id: i32) -> Option<Command> {
        self.active.iter().find(|(_, a)| a.0 == id).map(|(c, _)| *c)
    }
}

impl Drop for Hotkeys {
    fn drop(&mut self) {
        self.pause();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const F11: u16 = 0x7A;
    const F12: u16 = 0x7B;

    fn key(key: u16) -> Hotkey {
        Hotkey { shift: true, ..Hotkey::ctrl_alt(key) }
    }

    /// Another program that owns a shortcut, or tries to get it.
    fn elsewhere(k: Hotkey, then: impl FnOnce(bool) + Send + 'static) {
        std::thread::spawn(move || {
            let got = register(None, 99, k);
            then(got);
        })
        .join()
        .unwrap();
    }

    #[test]
    fn taken_shortcut_keeps_the_old_one() {
        let mut mine = Hotkeys::new(None);
        assert_eq!(mine.set(Command::Stop, Some(key(F12))), Ok(()));

        let (ready, wait_ready) = std::sync::mpsc::channel();
        let (done, wait_done) = std::sync::mpsc::channel::<()>();
        let other = std::thread::spawn(move || {
            assert!(register(None, 99, key(F11)));
            ready.send(()).unwrap();
            let _ = wait_done.recv();
        });
        wait_ready.recv().unwrap();
        assert_eq!(mine.set(Command::Stop, Some(key(F11))), Err(Taken));
        elsewhere(key(F12), |got| assert!(!got, "the old shortcut must still be ours"));
        done.send(()).unwrap();
        other.join().unwrap();

        mine.pause();
        elsewhere(key(F12), |got| assert!(got, "free while recording a new shortcut"));
        mine.resume();
        elsewhere(key(F12), |got| assert!(!got));
        assert_eq!(mine.set(Command::Stop, None), Ok(()));
        elsewhere(key(F12), |got| assert!(got, "a cleared shortcut is free"));
    }

    #[test]
    fn a_shortcut_taken_while_recording_is_noticed_and_comes_back() {
        const F10: u16 = 0x79;
        let mut mine = Hotkeys::new(None);
        mine.set(Command::Stop, Some(key(F10))).unwrap();
        mine.pause();
        let (ready, wait_ready) = std::sync::mpsc::channel();
        let (done, wait_done) = std::sync::mpsc::channel::<()>();
        let other = std::thread::spawn(move || {
            assert!(register(None, 99, key(F10)));
            ready.send(()).unwrap();
            let _ = wait_done.recv();
            release(None, 99);
        });
        wait_ready.recv().unwrap();
        mine.resume();
        assert!(!mine.is_active(Command::Stop), "the settings page must show that it does not work");
        assert_eq!(mine.set(Command::Stop, Some(key(F10))), Err(Taken));
        done.send(()).unwrap();
        other.join().unwrap();
        assert_eq!(mine.set(Command::Stop, Some(key(F10))), Ok(()));
        assert!(mine.is_active(Command::Stop));
        elsewhere(key(F10), |got| assert!(!got));
    }

    #[test]
    fn every_sign_has_a_label() {
        for k in (0xBA..=0xC0).chain(0xDB..=0xDE).map(key) {
            let l = labels(k);
            assert!(l.len() == 4 && l[3].chars().all(|c| !c.is_control()) && !l[3].is_empty(), "{l:?}");
        }
        assert_eq!(labels(key(F11)), ["Ctrl", "Alt", "Shift", "F11"]);
    }

    #[test]
    fn a_press_finds_its_command() {
        let mut mine = Hotkeys::new(None);
        mine.set(Command::Restart, Some(key(0x78))).unwrap();
        let id = mine.active[&Command::Restart].0;
        assert_eq!(mine.command(id), Some(Command::Restart));
        assert_eq!(mine.command(12345), None);
    }
}
