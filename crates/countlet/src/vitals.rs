//! Which components are in use, and an entry about them in the log: when one starts or stops, and every hour.
//! So an empty log can only mean that CountLet was not open.

use crate::{diag, parts::saved::Saved, signal::Me, win::startup};
use countlet_core::{
    alerts::Alert,
    health::Component,
    log::What,
    settings::Settings,
};
use slint::{Timer, TimerMode};
use std::{cell::RefCell, rc::Rc, time::Duration};

const HOUR: Duration = Duration::from_secs(3600);

pub struct Vitals {
    me: Me<Vitals>,
    saved: Rc<Saved>,
    /// Those in use at the last look, and the settings then.
    used: RefCell<Vec<Component>>,
    settings: RefCell<Settings>,
    hourly: Timer,
}

/// Whether the user has turned this part off, or does not use it.
pub fn is_off(c: Component, s: &Settings, startup: bool) -> bool {
    match c {
        Component::Widget => !s.ticklet,
        Component::Timer | Component::Tray | Component::Settings => false,
        Component::Sound => Alert::ALL.iter().all(|a| s.alerts.of(*a).sound.is_none()),
        Component::Shortcuts => s.shortcuts.values().all(Option::is_none),
        Component::Snapping => !(s.snap.title_bar || s.snap.taskbar),
        Component::Away => !s.away.on,
        Component::Usage => !s.usage.on,
        Component::Browsers => !s.usage.needs_browsers(),
        Component::Ai => !s.usage.ai.on,
        Component::Startup => !startup,
    }
}

impl Vitals {
    pub fn new(saved: Rc<Saved>) -> Rc<Self> {
        let settings = saved.settings().clone();
        Rc::new_cyclic(|me| Vitals { me: Me::new(me), saved, used: RefCell::default(), settings, hourly: Timer::default() })
    }

    pub fn start(&self) {
        self.follow();
        self.hourly.start(TimerMode::Repeated, HOUR, self.me.call(Vitals::check));
    }

    fn check(&self) {
        diag::note(What::Checked(diag::health().failing() as u8));
    }

    /// The settings may be different now.
    pub fn follow(&self) {
        let now = self.saved.settings().borrow();
        diag::set_detailed(now.diagnostics.detailed);
        now.changes_since(&self.settings.borrow()).into_iter().for_each(diag::did);
        let startup = startup::is_on();
        let used: Vec<_> = Component::ALL.into_iter().filter(|c| !is_off(*c, &now, startup)).collect();
        let before = self.used.replace(used.clone());
        let health = diag::health();
        // One that has failed has its own line.
        used.iter().filter(|c| !before.contains(c) && health.problem(**c).is_none()).for_each(|c| diag::note(What::Started(*c)));
        before.iter().filter(|c| !used.contains(c)).for_each(|c| diag::note(What::Off(*c)));
        self.settings.replace(now.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unused_components_are_off() {
        let mut s = Settings::default();
        let off = |s: &Settings| Component::ALL.into_iter().filter(|c| is_off(*c, s, false)).count();
        let before = off(&s);
        Alert::ALL.iter().for_each(|a| s.alerts.of_mut(*a).sound = None);
        s.ticklet = false;
        assert_eq!(off(&s), before + 2);
        assert!(!is_off(Component::Startup, &s, true));
    }
}
