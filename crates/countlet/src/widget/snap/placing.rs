//! The user puts TickLet into the title bar of one app by hand. Until they are done, it goes nowhere by itself.

use super::{belong::Home, Snap, Why};
use crate::{
    widget::{room, seat::Sitting},
    win::reader::{Found, Look},
};
use countlet_core::{finding::Level, settings::Place};

/// Where it was before.
#[derive(Default)]
pub(super) struct Before(Option<Home>);

impl Snap {
    pub fn start_placing(&self, window: isize) {
        self.settle.stop();
        self.doubt.take();
        self.before.replace(Before(self.home.take()));
        self.placing.set(window);
        self.stage.placing.set(true);
        self.ask_bar(window, Why::Placing);
    }

    /// What is in this title bar. It goes there, so that the user only has to move it along.
    pub(super) fn begin_placing(&self, found: Found) {
        if found.window != self.placing.get() {
            return;
        }
        let Look::Bar(bar) = found.bar else { return self.placing_lost.send(()) };
        let wanted = self.read(|s| s.spot(&found.app)).map(|off| bar.width - off);
        let Some((spot, size)) = room::find(&self.stage, &bar, room::wish(&self.stage, false, false), None, wanted) else {
            return self.placing_lost.send(());
        };
        let off = bar.width - spot.right;
        self.sit(Sitting { window: found.window, taskbar: false, app: found.app, bar, off, disc: spot.disc, size, by: Level::Hand, loose: false });
        self.placing_ready.send(());
    }

    /// Dropped while it is placed. Gives whether that was in the title bar.
    pub(super) fn placed(&self, target: Option<Sitting>) -> bool {
        let there = target.filter(|t| t.window == self.placing.get());
        let sits = there.is_some();
        if let Some(t) = there {
            self.sit(t);
        }
        sits
    }

    /// The user is done, or wants nothing changed. Gives whether its place was saved.
    pub fn end_placing(&self, save: bool) -> bool {
        let window = self.placing.replace(0);
        self.stage.placing.set(false);
        let before = self.before.take();
        self.asked.set(None);
        match self.stage.seat.get().filter(|s| save && s.window == window && window != 0) {
            Some(s) => {
                self.set_place(Place::TitleBar);
                self.write(|r| r.set_level(&s.app, Level::Hand));
                self.sync();
                self.sit_where_put(s);
                true
            }
            None => {
                self.home.replace(before.0);
                self.watch.take();
                self.stage.get_up();
                self.sync();
                self.return_to_place();
                false
            }
        }
    }
}
