//! The widget. Each layer uses only the ones before it:
//! what is known (`seat`, `sight`), how it looks and where it is (`stage`), moving there (`travel`), room in a bar
//! (`room`, `aim`), choosing a place (`snap`), what it says (`tail`, `inbox`), being in the settings
//! (`indoors`) or placed by hand (`placing`), staying out of the way (`away`), and the mouse (`hand`).

pub mod aim;
pub mod away;
mod full_bar;
pub mod hand;
pub mod around;
pub mod inbox;
pub mod indoors;
pub mod placing;
mod room;
mod seat;
mod sight;
pub mod ring;
pub mod snap;
pub mod stage;
pub mod tail;
pub mod travel;
mod way;
