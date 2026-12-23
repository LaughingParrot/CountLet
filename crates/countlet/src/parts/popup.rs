//! What all windows of Countlet have in common when they open and close.

use crate::win::window;
use slint::{winit_030::WinitWindowAccessor, ComponentHandle, PhysicalPosition, Timer};
use std::time::Duration;
use windows::Win32::Foundation::HWND;

/// Shows a window. `ready` runs once Windows knows it, which is only after the first turn of the event loop.
pub fn show<W: ComponentHandle + 'static>(w: &W, at: (i32, i32), ready: impl FnOnce(&W, HWND) + 'static) -> bool {
    w.window().set_position(PhysicalPosition::new(at.0, at.1));
    if w.show().is_err() {
        return false;
    }
    let weak = w.as_weak();
    let _ = slint::spawn_local(async move {
        let Some(w) = weak.upgrade() else { return };
        if w.window().winit_window().await.is_ok() {
            if let Some(h) = window::handle(w.window()) {
                ready(&w, h);
            }
        }
    });
    true
}

pub fn close(w: impl ComponentHandle + 'static) {
    let _ = w.hide();
    // It may be running the code that closes it.
    Timer::single_shot(Duration::ZERO, move || drop(w));
}
