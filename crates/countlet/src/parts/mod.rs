//! Parts of the interface with one job each. They get what they need as values and tell what happened as values or
//! through a callback, so none of them knows the app that uses them.

pub mod body;
pub mod card;
pub mod ghost;
pub mod grip;
pub mod message;
pub mod note;
pub mod pause_screen;
pub mod pill;
mod popup;
pub mod rest_screen;
pub mod saved;
pub mod shortcuts;
pub mod sounds;
pub mod tray_icon;
pub mod views;

pub use popup::{close, show};
