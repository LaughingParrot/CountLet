//! The icon beside the clock.

use crate::{diag, signal::Signal, win::{screens, tray}, Tray};
use countlet_core::health::Problem;
use slint::{Timer, TimerMode};
use std::{cell::{Cell, RefCell}, rc::Rc, time::Duration};

/// How often it looks whether everything is in place, at first and when that has not helped.
const LOOK: Duration = Duration::from_millis(200);
const LATER: Duration = Duration::from_secs(5);
/// After so many looks without its window, the icon is made anew.
const ANEW: u32 = 25;
/// After so many, the user hears of it. It is still tried.
const TELL: u32 = 50;
/// If Windows does not show it after so many, there is no taskbar. Slint hears by itself when one comes.
const ENOUGH: u32 = 40;

#[derive(Default)]
pub struct TrayIcon {
    icon: RefCell<Option<Tray>>,
    look: Timer,
    looks: Cell<u32>,
    /// The last tip, for an icon that is made anew.
    tip: RefCell<String>,
    pub clicked: Signal,
    /// The mouse points at it.
    pub pointed: Signal,
}

impl TrayIcon {
    pub fn show(self: &Rc<Self>) -> Result<(), slint::PlatformError> {
        self.make()?;
        self.check();
        Ok(())
    }

    fn make(self: &Rc<Self>) -> Result<(), slint::PlatformError> {
        pretend!(|d| {
            drop(d);
            Ok(())
        });
        // The old one goes first, so there are never two.
        self.icon.take();
        let tray = Tray::new()?;
        let me = Rc::downgrade(self);
        tray.on_open(move || {
            if let Some(me) = me.upgrade() {
                me.clicked.send(());
            }
        });
        tray.on_quit(|| {
            let _ = slint::quit_event_loop();
        });
        let tip = self.tip.borrow().clone();
        if !tip.is_empty() {
            tray.set_tip(tip.into());
        }
        tray.show()?;
        self.icon.replace(Some(tray));
        self.fit();
        Ok(())
    }

    /// Makes sure that the icon is there and that its clicks arrive. Both can take long while the computer is busy, and
    /// after a sleep the icon can be gone.
    pub fn check(self: &Rc<Self>) {
        self.looks.set(0);
        self.look_every(LOOK);
        self.look();
    }

    fn look_every(self: &Rc<Self>, time: Duration) {
        let me = Rc::downgrade(self);
        self.look.start(TimerMode::Repeated, time, move || {
            if let Some(me) = me.upgrade() {
                me.look();
            }
        });
    }

    fn look(self: &Rc<Self>) {
        let n = self.looks.get() + 1;
        self.looks.set(n);
        if tray::watch() {
            diag::works(Problem::TrayIcon);
            if tray::is_shown() || n > ENOUGH {
                self.look.stop();
            } else if n.is_multiple_of(5) {
                tray::add_again();
            }
            return;
        }
        if n.is_multiple_of(ANEW) {
            let _ = self.make();
        }
        if n == TELL {
            diag::failed(Problem::TrayIcon, 0);
            self.look_every(LATER);
        }
    }

    pub fn set_tip(&self, text: &str) {
        pretend!(also |d| d.tip.replace(text.into()));
        self.tip.replace(text.into());
        if let Some(t) = self.icon.borrow().as_ref() {
            t.set_tip(text.into());
        }
    }

    /// Picks the icon drawn for the display scale of the main screen.
    pub fn fit(&self) {
        if let Some(t) = self.icon.borrow().as_ref() {
            t.set_size((screens::main_scale() * 16.0).round() as i32);
        }
    }
}
