//! Shortcuts that work in any app.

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
