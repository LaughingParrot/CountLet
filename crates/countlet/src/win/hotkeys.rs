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
    active: BTreeMap<Command, (i32, Hotkey)>,
    next_id: i32,
}

fn register(window: Option<HWND>, id: i32, k: Hotkey) -> bool {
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

impl Hotkeys {
    pub fn new(window: Option<HWND>) -> Self {
        Hotkeys { window, active: BTreeMap::new(), next_id: 1 }
    }

    /// Takes the new shortcut before giving up the old one, so a failure changes nothing.
    pub fn set(&mut self, c: Command, k: Option<Hotkey>) -> Result<(), Taken> {
        let old = self.active.get(&c).copied();
        if old.map(|o| o.1) == k {
            return Ok(());
        }
        if let Some(k) = k {
            let id = self.next_id;
            if !register(self.window, id, k) {
                return Err(Taken);
            }
            self.next_id += 1;
            self.active.insert(c, (id, k));
        } else {
            self.active.remove(&c);
        }
        if let Some((id, _)) = old {
            release(self.window, id);
        }
        Ok(())
    }

    /// Lets the settings page receive the keys while a new shortcut is recorded.
    pub fn pause(&mut self) {
        self.active.values().for_each(|(id, _)| release(self.window, *id));
    }

    pub fn resume(&mut self) {
        self.active.values().for_each(|(id, k)| {
            register(self.window, *id, *k);
        });
    }

    pub fn is_active(&self, c: Command) -> bool {
        self.active.contains_key(&c)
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
    fn a_press_finds_its_command() {
        let mut mine = Hotkeys::new(None);
        mine.set(Command::Restart, Some(key(0x79))).unwrap();
        let id = mine.active[&Command::Restart].0;
        assert_eq!(mine.command(id), Some(Command::Restart));
        assert_eq!(mine.command(12345), None);
    }
}
