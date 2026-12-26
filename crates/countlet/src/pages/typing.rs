//! Whoever presses anything beside a number field has finished typing.

use crate::Typing;
use slint::winit_030::winit::event::{ElementState, WindowEvent};
use std::cell::Cell;

/// Where the mouse is in one window.
#[derive(Default)]
pub struct Presses(Cell<(f32, f32)>);

impl Presses {
    /// Before the window itself sees the event, so that the time already counts when a button does its work.
    pub fn see(&self, e: &WindowEvent, scale: f32, typing: Typing<'_>) {
        match e {
            WindowEvent::CursorMoved { position, .. } => self.0.set((position.x as f32 / scale, position.y as f32 / scale)),
            WindowEvent::MouseInput { state: ElementState::Pressed, .. } => typing.invoke_press(self.0.get().0, self.0.get().1),
            // Otherwise the field would be marked again when the window comes back.
            WindowEvent::Focused(false) => typing.invoke_leave(),
            _ => {}
        }
    }
}
