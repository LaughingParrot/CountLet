//! What the tray icon says when the mouse points at it. It is worked out only then.

use crate::{
    parts::{saved::Saved, tray_icon::TrayIcon},
    signal::Me,
    timing::Timing,
    tracking::Tracking,
    usage::{Ask, Report},
    win::clock,
};
use countlet_core::{
    engine::{Mode, State},
    glance::{Coming, Glance},
    status::{pause_text, tracking_text},
};
use std::rc::Rc;

const MINUTE: i64 = 60_000;
const DAY: i64 = 24 * 60 * MINUTE;

pub struct TrayTip {
    saved: Rc<Saved>,
    timing: Rc<Timing>,
    tracking: Rc<Tracking>,
    tray: Rc<TrayIcon>,
}

impl TrayTip {
    pub fn new(saved: Rc<Saved>, timing: Rc<Timing>, tracking: Rc<Tracking>, tray: Rc<TrayIcon>) -> Rc<Self> {
        let tip = Rc::new_cyclic(|me| {
            tray.pointed.connect(Me::new(me).link(|t: &TrayTip, ()| t.refresh()));
            TrayTip { saved, timing, tracking, tray }
        });
        tip.show(None, None, None);
        tip
    }

    /// Shows at once what is known here, and asks for the rest.
    fn refresh(&self) {
        if self.tracking.is_running() {
            self.tracking.ask(Ask::Glance);
        } else {
            self.show(None, None, None);
        }
    }

    pub fn take(&self, r: &Report) {
        if let Report::Glance { today, rest, focus } = r {
            self.show(*today, *rest, *focus);
        }
    }

    fn show(&self, today: Option<i64>, rest: Option<i64>, focus: Option<i64>) {
        let (now, view) = (clock::utc(), self.timing.view());
        let timer = (self.timing.mode() == Mode::Timer && view.state == State::Running).then_some(view.secs as i64 * 1000);
        let s = self.saved.settings().borrow();
        let bed = s.sleeps().then(|| {
            (i64::from(s.health.sleep.bed) * MINUTE - i64::from(clock::secs_of_day()) * 1000).rem_euclid(DAY)
        });
        let all = [(Coming::TimerEnd, timer), (Coming::FocusEnd, focus), (Coming::Break, rest), (Coming::Bedtime, bed)];
        let glance = Glance {
            frozen: s.frozen_until.filter(|p| p.lasts(now)).map(|p| pause_text(p, now, clock::secs_of_day())),
            quiet: s.health.is_paused(now),
            tracking: tracking_text(s.tracks(now), now, clock::secs_of_day()),
            today,
            coming: all.into_iter().filter_map(|(what, ms)| Some((what, ms?))).collect(),
        };
        self.tray.set_tip(&glance.text());
    }
}
