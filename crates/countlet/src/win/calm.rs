//! Keeps the whole computer quiet during a break: pauses what plays, and mutes the rest. During a call it does nothing.
//! What is muted is noted in a file until its sound is back, as `hush` does it.

use super::{call, hush::AllQuiet, media::{Paused, Stop}};
use std::{
    path::PathBuf,
    sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender},
    thread::Builder,
    time::Duration,
};
use super::com::Com;

/// Something may begin to play during the break.
const LOOK: Duration = Duration::from_secs(2);
const LAST_WORDS: Duration = Duration::from_millis(700);

/// It is calm until this ends.
pub struct Calm {
    stop: Stop,
    alive: Sender<()>,
    ended: Receiver<()>,
}

fn with_com(work: impl FnOnce()) {
    let _com = Com::shared();
    work();
}

impl Calm {
    pub fn start(file: PathBuf) -> Option<Calm> {
        let (alive, end) = channel::<()>();
        let (last, ended) = channel::<()>();
        let stop = Stop::default();
        pretend!(|d| {
            drop((file, end, last));
            d.calm.set(true);
            Some(Calm { stop, alive, ended })
        });
        let signal = stop.clone();
        let thread = Builder::new().name("calm".into()).spawn(move || {
            let _last = last;
            with_com(|| keep(file, &end, signal));
        });
        thread.ok().map(|_| Calm { stop, alive, ended })
    }

    /// Everything plays again. With `wait`, CountLet closes, so this must be done now.
    pub fn end(self, wait: bool) {
        pretend!(also |d| d.calm.set(false));
        self.stop.request();
        drop(self.alive);
        if wait {
            let _ = self.ended.recv_timeout(LAST_WORDS);
        }
    }
}

fn keep(file: PathBuf, end: &Receiver<()>, stop: Stop) {
    let (mut quiet, mut paused) = (AllQuiet::new(file, stop.clone()), Paused::default());
    loop {
        if call::is_on() {
            quiet.end();
        } else {
            paused.pause_all(&stop);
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
        let _ = Builder::new().name("sound back".into()).spawn(|| with_com(|| AllQuiet::new(file, Stop::default()).end()));
    }
}
