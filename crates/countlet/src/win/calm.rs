//! Keeps the whole computer quiet during a break: pauses what plays, and mutes the rest. During a call it does nothing.
//! What is muted is noted in a file until its sound is back, as `hush` does it.

use super::{call, hush::AllQuiet, media::Paused};
use std::{
    path::PathBuf,
    sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender},
    thread::Builder,
    time::Duration,
};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

/// Something may begin to play during the break.
const LOOK: Duration = Duration::from_secs(2);
const LAST_WORDS: Duration = Duration::from_millis(700);

/// It is calm until this ends.
pub struct Calm {
    alive: Sender<()>,
    ended: Receiver<()>,
}

fn with_com(work: impl FnOnce()) {
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    work();
    if com {
        unsafe { CoUninitialize() };
    }
}

impl Calm {
    pub fn start(file: PathBuf) -> Option<Calm> {
        let (alive, end) = channel::<()>();
        let (last, ended) = channel::<()>();
        pretend!(|d| {
            drop((file, end, last));
            d.calm.set(true);
            Some(Calm { alive, ended })
        });
        let thread = Builder::new().name("calm".into()).spawn(move || {
            let _last = last;
            with_com(|| keep(file, &end));
        });
        thread.ok().map(|_| Calm { alive, ended })
    }

    /// Everything plays again. With `wait`, CountLet closes, so this must be done now.
    pub fn end(self, wait: bool) {
        pretend!(also |d| d.calm.set(false));
        drop(self.alive);
        if wait {
            let _ = self.ended.recv_timeout(LAST_WORDS);
        }
    }
}

fn keep(file: PathBuf, end: &Receiver<()>) {
    let (mut quiet, mut paused) = (AllQuiet::new(file), Paused::default());
    loop {
        if call::is_on() {
            quiet.end();
        } else {
            paused.pause_all();
            quiet.quieten();
        }
        if end.recv_timeout(LOOK) != Err(RecvTimeoutError::Timeout) {
            break;
        }
    }
    quiet.end();
    // Music must not begin in the middle of a call.
    if !call::is_on() {
        paused.resume();
    }
}

/// Gives back the sound of what was muted when CountLet ended without a word.
pub fn repair(file: PathBuf) {
    if file.exists() {
        let _ = Builder::new().name("sound back".into()).spawn(|| with_com(|| AllQuiet::new(file).end()));
    }
}
