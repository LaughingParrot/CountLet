//! The widget. Each layer uses only the ones before it:
//! what is known (`seat`, `sight`), how it looks and where it is (`stage`), moving there (`travel`), room in a bar
//! (`room`, `aim`), choosing a place (`snap`), what it says (`tail`, `inbox`), staying out of the way (`away`, `beside`), and the mouse (`hand`).

mod aim;
pub mod away;
pub mod beside;
mod full_bar;
pub mod hand;
pub mod around;
pub mod inbox;
mod room;
mod seat;
mod sight;
pub mod ring;
pub mod snap;
pub mod stage;
pub mod tail;
pub mod travel;
