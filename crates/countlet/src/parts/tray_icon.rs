//! The icon beside the clock.

use crate::{diag, signal::Signal, win::{screens, window}, Tray};
use countlet_core::health::Problem;
use slint::Timer;
use std::{cell::RefCell, rc::Rc, time::Duration};

#[derive(Default)]
pub struct TrayIcon {
    icon: RefCell<Option<Tray>>,
    pub clicked: Signal,
    /// The mouse points at it.
    pub pointed: Signal,
}

impl TrayIcon {
    pub fn show(self: &Rc<Self>) -> Result<(), slint::PlatformError> {
        pretend!(|d| {
            drop(d);
            Ok(())
        });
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
        tray.show()?;
        self.icon.replace(Some(tray));
        self.fit();
        // The icon's window may be made only after the first turn of the event loop.
        if !window::watch_tray() {
            Timer::single_shot(Duration::from_millis(500), || {
                if !window::watch_tray() {
                    diag::failed(Problem::TrayIcon, 0);
                }
            });
        }
        Ok(())
    }

    pub fn set_tip(&self, text: &str) {
        pretend!(also |d| d.tip.replace(text.into()));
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
