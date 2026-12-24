//! The widget. Each layer uses only the ones before it:
//! what is known (`seat`, `sight`), how it looks and where it is (`stage`), moving there (`travel`), room in a bar
//! (`room`, `aim`), choosing a place (`snap`), staying out of the way (`away`), and the mouse (`hand`).

mod aim;
pub mod away;
mod full_bar;
pub mod hand;
mod room;
mod seat;
mod sight;
pub mod snap;
pub mod stage;
pub mod tail;
pub mod travel;
