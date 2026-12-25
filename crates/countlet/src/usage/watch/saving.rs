//! Writing what was seen, and reading it again together with what is not written yet.

use super::{events::{last_input, now}, Thread, DAY, NEWER, NOT_SAVED};
use crate::{diag, usage::{figures::Reach, store::{Fault, Rows, Store}, Report}, win::clock};
use countlet_core::{health::Problem, settings::Keep};

impl<T: Fn(Report)> Thread<T> {
    /// Opens the database if needed and writes everything new.
    pub(super) fn save(&mut self) {
        self.save_as(last_input());
    }

    /// For the end: nothing can be dated back any more.
    pub(super) fn save_last(&mut self) {
        self.save_as(i64::MAX);
    }

    fn save_as(&mut self, sure: i64) {
        if self.watcher.has_news() {
            let done = self.try_save(sure);
            self.report(done);
        }
    }

    pub(super) fn report(&mut self, done: Result<(), Fault>) -> bool {
        let trouble = done.as_ref().err().map(|f| if f.text.contains("another version") { NEWER } else { NOT_SAVED });
        match &done {
            Ok(()) => {
                diag::works(Problem::UsageSave);
                diag::works(Problem::UsageNewer);
            }
            Err(f) => diag::failed(if trouble == Some(NEWER) { Problem::UsageNewer } else { Problem::UsageSave }, f.code),
        }
        if done.is_err_and(|f| f.is_damage()) {
            // Opening it again sets the damaged file aside.
            self.store = None;
        }
        if self.trouble != Some(trouble) {
            self.trouble = Some(trouble);
            (self.tell)(Report::Trouble(trouble));
        }
        trouble.is_none()
    }

    pub(super) fn try_save(&mut self, sure: i64) -> Result<(), Fault> {
        let store = match &mut self.store {
            Some(s) => s,
            none => {
                let new = none.insert(Store::open(&self.path)?);
                self.watcher.tell_all_runs();
                new
            }
        };
        let today = clock::day_start();
        if self.tidied != today && store.newest()?.is_some_and(|t| clock::utc() - t > 2 * DAY) {
            // After a long break, or because the date is wrong. Then nothing may be deleted yet.
            self.tidied = today;
        }
        self.watcher.flush(now().at, sure, |r, p, d, b| store.write(r, p, d, b))?;
        if self.tidied != today {
            forget_older(store, self.watcher.settings().keep)?;
            self.tidied = today;
        }
        Ok(())
    }

    /// What was recorded up to this moment. Nothing if it cannot be read, which is told then.
    pub(super) fn recent(&mut self, reach: Reach) -> Option<Rows> {
        if self.store.is_none() {
            let done = self.try_save(last_input());
            self.report(done);
        }
        let store = self.store.as_ref()?;
        let days = reach.days();
        let (from, to) = (days[0], days[days.len() - 1]);
        let new = self.watcher.show_untold(now().at, last_input(), |r, p, d, _| store.preview((r, p, d), from, to));
        // Another program may hold the database just now. Then the newest minute is missing.
        match new.or_else(|f| if f.is_damage() { Err(f) } else { store.read(from, to) }) {
            Ok(rows) => Some(rows),
            Err(f) => {
                self.report(Err(f));
                None
            }
        }
    }
}

pub(super) fn forget_older(store: &mut Store, keep: Keep) -> Result<(), Fault> {
    keep.days().map_or(Ok(()), |days| store.forget_older(clock::utc() - i64::from(days) * DAY))
}
