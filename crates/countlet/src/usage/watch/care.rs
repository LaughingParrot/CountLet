//! Health reminders and the focus: what is due, and what a pause screen covers and makes quiet.

use super::{events::{last_input, now}, Thread, CARE};
use crate::{usage::{store::Rows, watcher::Now, Report}, win::{clock, hush::{self, Hush, Scene}, link, program::{behind, each_window, Seen}, quiet}};
use countlet_core::{
    alerts::Alert,
    browser::{is_within, placed},
    ahead::Ahead,
    care::{cover_of, Care, Cover, Moment, Warning, REST},
    focus::{Focus, FocusList, FocusNotice},
    report,
    settings::HealthSettings,
};
use std::{collections::HashMap, ffi::c_void};
use windows::Win32::Foundation::HWND;

/// In milliseconds.
const SOON: i64 = 100;

/// As long as the pill can be seen.
const PILL_MS: i64 = 5000;

/// Two times that differ by less are the same moment.
const SAME_MS: i64 = 200;

impl<T: Fn(Report)> Thread<T> {
    /// Tells the reminders and the focus what is in front, and the user what is due.
    pub(super) fn attend(&mut self) {
        if !self.ready || !self.health.is_active() && self.focus.is_none() {
            return;
        }
        let care = if self.health.is_active() { self.attend_to_care() } else { None };
        self.tell_ahead();
        let next = care.into_iter().chain(self.attend_to_focus()).min();
        self.set_timer(CARE, next.map(|ms| ms.clamp(10, 3_600_000) as u32));
    }

    /// Only when a reminder has moved, such as with another app in front.
    pub(super) fn tell_ahead(&mut self) {
        let up = now().at.up;
        let ahead = if self.health.is_active() { self.care.ahead(up) } else { Ahead::default() };
        // One that is due already stays the same while it waits.
        let due = [ahead.regular, ahead.rest].map(|left| left.map(|ms| if ms == 0 { 0 } else { up + ms }));
        let moved = |(a, b): (&Option<i64>, &Option<i64>)| match (a, b) {
            (Some(a), Some(b)) => (a - b).abs() > SAME_MS,
            (a, b) => a != b,
        };
        if due.iter().zip(&self.ahead).any(moved) {
            self.ahead = due;
            (self.tell)(Report::Ahead(ahead));
        }
    }

    /// Gives after how many milliseconds to look again.
    fn attend_to_focus(&mut self) -> Option<i64> {
        let (health, exe, window) = (&self.health, self.watcher.exe(), self.front);
        let (focus, _) = self.focus.as_mut()?;
        // A look into CountLet is neither with the targets nor away from them.
        let (front, up) = (self.watcher.in_front().filter(|_| !self.watcher.is_own()), now().at.up);
        if front.as_ref().is_some_and(|f| focus.is_target(f)) {
            self.focus_window = window.0 as isize;
        }
        focus.front(front.as_ref(), up);
        let held = || !health.passes.contains(&Alert::Focus) && quiet::is_on(health, exe, window);
        let (notice, next) = focus.look(up, held);
        let over = matches!(notice, Some(FocusNotice::Over { .. }));
        if let Some(n) = notice {
            (self.tell)(Report::FocusNotice(n, self.focus_window));
        }
        if over {
            self.begin_focus(None);
        }
        (!over).then_some(next)
    }

    pub(super) fn begin_focus(&mut self, list: Option<FocusList>) {
        let was = self.focus.is_some();
        self.focus = list.map(|l| (Focus::start(l.clone(), now().at.up), l));
        self.focus_window = 0;
        if was || self.focus.is_some() {
            self.tell_focus();
        }
        if self.focus.is_none() && !self.health.is_active() {
            self.set_timer(CARE, None);
        }
    }

    pub(super) fn tell_focus(&mut self) {
        let up = now().at.up;
        (self.tell)(Report::Focus(self.focus.as_mut().map(|(f, _)| f.going(up))));
    }

    /// Gives after how many milliseconds to look again.
    fn attend_to_care(&mut self) -> Option<i64> {
        // Known within a moment after the start. A break that is due must not be said to wait for a call that is only assumed.
        let Some(in_call) = (self.call)() else { return Some(SOON) };
        let t = now();
        let today = clock::day_start();
        let before = std::mem::replace(&mut self.day, today);
        if before != today {
            self.stale = true;
            self.care.new_day();
        }
        let (stops, over) = self.watcher.stops();
        if std::mem::replace(&mut self.stops, stops) != stops {
            self.care.stop(over);
        }
        if std::mem::take(&mut self.stale) {
            self.count_today(t);
        }
        match self.watcher.in_front() {
            Some(f) => self.care.front(f, t.at.up),
            None => self.care.stop(t.at.up),
        }
        let gone = |(app, since): &(String, i64)| Some(app.as_str()) != self.watcher.exe() && t.at.up - since < PILL_MS;
        if self.pill.as_ref().is_some_and(gone) {
            self.pill = None;
            (self.tell)(Report::PillOver);
        }
        let m = Moment { up: t.at.up, wall: t.at.wall, of_day: i64::from(clock::secs_of_day()) * 1000 };
        let (health, exe, front) = (&self.health, self.watcher.exe(), self.front);
        let step = self.care.look(m, clock::since_input().as_millis() as i64, in_call, || quiet::is_on_without_call(health, exe, front));
        if let Some(secs) = step.spent {
            self.pill = self.watcher.exe().map(|exe| (exe.to_owned(), t.at.up));
            (self.tell)(Report::Pill { secs, window: self.front.0 as isize });
        }
        // Whoever turned reminders off for now is told nothing, also not in a call.
        if !step.calls.is_empty() && !quiet::is_on_without_call(&self.health, self.watcher.exe(), self.front) {
            step.calls.iter().for_each(|n| (self.tell)(Report::CallNotice(*n)));
        }
        self.warn(step.warning);
        self.quiet = quiet_sites(&step.covers, step.lifted, self.watcher.in_front().and_then(|f| f.site.map(|s| placed(&s, &f.exe))));
        self.cover(if step.lifted { Vec::new() } else { step.covers });
        self.closing = self.closing.filter(|(_, until)| t.at.up < *until);
        self.hush();
        if let Some(n) = step.notice {
            (self.tell)(Report::Notice(n));
        }
        step.next.into_iter().chain(self.closing.map(|(_, until)| until - t.at.up)).min()
    }

    /// Only what is under a pause screen becomes quiet. It stays so until that may be used again.
    fn hush(&mut self) {
        let apps: Vec<isize> = self.covers.iter().filter(|c| !c.0).map(|c| c.2).collect();
        if self.hush.is_none() {
            let Some(file) = self.path.parent().map(hush::file_in) else { return };
            if apps.is_empty() && !file.exists() {
                return;
            }
            self.hush = Hush::start(file);
        }
        let scene = match self.watcher.in_front() {
            None => Scene::default(),
            Some(f) => {
                let in_front = self.covers.iter().any(|c| !c.0 && c.1.eq_ignore_ascii_case(&f.exe));
                // Windows would open an app muted if it closes muted.
                let closing = self.closing.map(|(w, _)| w);
                let leaves = closing.and_then(|w| match behind(HWND(w as *mut c_void)) {
                    Seen::App(p) => Some(p.exe),
                    _ => None,
                });
                let open = leaves.into_iter().chain((!in_front).then_some(f.exe)).collect();
                Scene { covered: apps.into_iter().filter(|w| Some(*w) != closing).collect(), open, in_front }
            }
        };
        if let Some(h) = &mut self.hush {
            h.show(scene);
        }
    }

    /// Tells what is about to be paused, once for each change.
    fn warn(&mut self, new: Option<Warning>) {
        let about = |w: &Option<Warning>| w.as_ref().map(|w| (w.cover.site, w.cover.name.clone(), w.since, w.long));
        if about(&self.warning) != about(&new) {
            self.warning = new.clone();
            (self.tell)(Report::Warning(new.map(|w| {
                let left = w.since + w.long - now().at.up;
                (w, left)
            })));
        }
    }

    /// In a call everything can be used and heard, also in the background. What is due after it comes by itself.
    pub(super) fn call_changed(&mut self, on: bool) {
        if on {
            self.cover(Vec::new());
            self.give_sound_back();
        }
    }

    /// Nothing is covered any more, whatever is in front.
    pub(super) fn give_sound_back(&mut self) {
        self.warn(None);
        self.quiet.clear();
        self.wish();
        if let Some(h) = self.hush.take() {
            h.end();
        }
    }

    /// Finds the windows that belong under a pause screen. Tells it only when something changes.
    pub(super) fn cover(&mut self, covers: Vec<Cover>) {
        let mut all = Vec::new();
        if !covers.is_empty() {
            let was = std::mem::take(&mut self.covers);
            // One on another virtual desktop keeps its pause screen.
            let hidden = |w: HWND| was.iter().any(|c| c.2 == w.0 as isize);
            self.browsers.keep_windows(link::exists);
            each_window(hidden, |window, p| {
                let id = window.0 as isize;
                let excepted = self.watcher.settings().is_excepted(&p.exe);
                if let Some(c) = cover_of(&covers, &p.exe, self.browsers.site_in(id)).filter(|_| !excepted) {
                    all.push((c.clone(), id));
                }
            });
            self.covers = was;
        }
        // Another order of the windows is no change.
        all.sort_by_key(|(_, window)| *window);
        let new: Vec<_> = all.iter().map(|(c, window)| (c.site, c.name.clone(), *window)).collect();
        if self.covers != new {
            self.covers = new;
            (self.tell)(Report::Covers(all));
        }
    }

    /// Everything of today, also from before CountLet was opened.
    pub(super) fn count_today(&mut self, t: Now) {
        self.save();
        if self.store.is_none() && self.path.exists() {
            // There was nothing to write, for example because only the desktop is in front.
            let done = self.try_save(last_input());
            self.report(done);
        }
        let (from, to) = (self.day, clock::day_after(self.day));
        let Some(mut rows) = self.store.as_ref().and_then(|s| s.read(from, to).ok()) else {
            self.stale = self.path.exists();
            return;
        };
        let settings = self.watcher.settings();
        rows.hide(settings);
        let stretch = stretch(&rows, t.at.wall);
        report::clip(&mut rows.spans, &mut rows.stays, from, to);
        let mut apps = HashMap::new();
        for s in &rows.spans {
            if let Some(app) = s.app {
                *apps.entry(rows.apps[app].exe.to_lowercase()).or_default() += s.stop - s.start;
            }
        }
        let mut sites = HashMap::new();
        for s in &rows.stays {
            let shown = &rows.sites[s.site];
            if settings.records(shown) {
                let exe = rows.spans.get(s.span).and_then(|s| s.app).map_or("", |a| &rows.apps[a].exe);
                *sites.entry(placed(&shown.key(), exe)).or_default() += s.stop - s.start;
            }
        }
        self.care.seed(apps, sites, stretch, t.at.up);
    }

    pub(super) fn mind(&mut self, s: HealthSettings) {
        if !self.health.is_active() {
            self.care = Care::default();
            self.stale = true;
            if s.is_active() && self.minded {
                self.care.begin_breaks_anew();
            }
        }
        self.minded = true;
        self.care.set(s.clone());
        self.health = s;
        if !self.health.is_active() {
            self.set_timer(CARE, None);
            self.tell_ahead();
            self.cover(Vec::new());
            self.give_sound_back();
        }
    }
}

/// The sites whose tabs must be quiet. While the pause screens are only lifted for a moment, the site in front may be
/// heard, but nothing in the background begins to play.
fn quiet_sites(covers: &[Cover], lifted: bool, front: Option<String>) -> Vec<String> {
    let heard = |name: &str| lifted && front.as_deref().is_some_and(|f| is_within(f, name));
    covers.iter().filter(|c| c.site && !heard(&c.name)).map(|c| c.name.clone()).collect()
}

/// How long the user has been at the computer without a break, if they still are.
fn stretch(rows: &Rows, now: i64) -> Option<i64> {
    let mut found: Option<(i64, i64)> = None;
    for s in rows.spans.iter().filter(|s| s.stop > s.start) {
        match &mut found {
            Some((_, stop)) if s.start - *stop < REST => *stop = s.stop.max(*stop),
            _ => found = Some((s.start, s.stop)),
        }
    }
    found.filter(|(_, stop)| now - stop < REST).map(|(start, _)| (now - start).max(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_covered_website_stays_quiet_in_the_background() {
        let cover = |site, name: &str| Cover { site, name: name.into(), title: String::new(), spent: 0 };
        let all = [cover(true, "a.org"), cover(false, "game.exe"), cover(true, "b.org/x")];
        assert_eq!(quiet_sites(&all, false, Some("m.a.org".into())), ["a.org", "b.org/x"]);
        assert_eq!(quiet_sites(&all, true, Some("m.a.org".into())), ["b.org/x"], "lifted: only what is in front may be heard");
        assert_eq!(quiet_sites(&all, true, None).len(), 2);
        assert!(quiet_sites(&[], false, None).is_empty());
    }
}
