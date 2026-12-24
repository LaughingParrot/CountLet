//! Staying out of the way: fading beside the user's work, and full screen.

use super::{sight::Full, snap::Snap, stage::Stage, travel::Travel};
use crate::{
    announcer::Announcer,
    diag,
    signal::Me,
    win::{bars, clock, hub::{self, News}, program::{behind, Seen}, window},
};
use countlet_core::{
    away::{full_screen_spot, is_beside, quiet_spot, spot_in, Beside},
    engine::{Action, Mode, State},
    geometry::{keep_visible, nearest, Anchor, Rect},
    health::Problem,
    settings::{AwaySettings, WhenFloating, WhenFull},
    status::short_length,
};
use slint::{Timer, TimerMode};
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

const LOOK: Duration = Duration::from_millis(400);
const QUESTION_TIME: Duration = Duration::from_secs(8);
const NOTE_TIME: Duration = Duration::from_secs(12);
/// Work counts as over after this long without mouse or keyboard.
const WORKING: Duration = Duration::from_secs(2);
/// A pause shorter than this belongs to the work.
const THINKING: Duration = Duration::from_secs(10);
/// The mouse or the text cursor this close is work beside the widget.
const CLOSE: f32 = 48.0;
/// A better place is at least this far from the mouse and the text cursor.
const FAR: f32 = 160.0;
/// The picture of the screen is this many times smaller, which makes looking for a place quick.
pub const SMALLER: i32 = 4;

pub struct Away {
    me: Me<Away>,
    stage: Rc<Stage>,
    travel: Rc<Travel>,
    snap: Rc<Snap>,
    announcer: Rc<Announcer>,
    look: Timer,
    beside: Cell<Beside>,
    /// The window for which the widget has moved already, or where the user has put it by hand.
    moved_for: Cell<isize>,
}

impl Away {
    pub fn new(stage: Rc<Stage>, travel: Rc<Travel>, snap: Rc<Snap>, announcer: Rc<Announcer>) -> Rc<Self> {
        Rc::new_cyclic(|me| Away {
            me: Me::new(me),
            stage,
            travel,
            snap,
            announcer,
            look: Timer::default(),
            beside: Cell::default(),
            moved_for: Cell::new(0),
        })
    }

    fn read<T>(&self, f: impl FnOnce(&AwaySettings) -> T) -> T {
        f(&self.stage.saved.settings().borrow().away)
    }

    fn write(&self, f: impl FnOnce(&mut AwaySettings)) {
        f(&mut self.stage.saved.settings().borrow_mut().away);
    }

    /// Runs only while there is something to stay out of.
    pub fn sync(&self) {
        let (beside, full) = self.read(|s| (s.on, s.minds_full_screen()));
        if beside || full {
            if !self.look.running() {
                self.look.start(TimerMode::Repeated, LOOK, self.me.call(Away::look_around));
            }
        } else {
            self.look.stop();
        }
        if !beside {
            self.stage.sight.is_beside.set(false);
            self.beside.take();
        }
        if !full {
            self.announcer.close_card();
            if self.stage.sight.leave().is_some() {
                self.leave_full_screen();
            }
        }
        self.stage.show_look();
        self.stage.show_or_hide();
    }

    pub fn front_changed(&self) {
        self.look_for_full_screen();
    }

    fn look_around(&self) {
        self.look_for_full_screen();
        self.look_beside();
        self.stage.show_look();
        self.stage.show_or_hide();
    }

    // ---- Beside the user's work ----

    /// It floats freely, and nobody holds it.
    fn may_move(&self) -> bool {
        !self.stage.seat.is_taken() && !self.stage.sight.is_full() && !self.stage.grip.is_moving()
    }

    fn look_beside(&self) {
        if !self.read(|s| s.on) {
            return;
        }
        let stage = &self.stage;
        let floats = self.may_move() && !stage.is_hidden();
        let now = clock::now();
        let r = stage.body.shape();
        let mouse = window::cursor();
        let busy = clock::since_input() < WORKING;
        let caret = if floats && busy { window::caret() } else { None };
        let close = |p| is_beside(r, p, stage.body.px(CLOSE));
        let beside = floats && busy && (close(mouse) || caret.is_some_and(close)) && !r.contains(mouse, 0);
        let mut state = self.beside.get();
        // A short pause in the work keeps it faint, so it does not blink with every thought.
        let pause = !busy && clock::since_input() < THINKING;
        let still = floats && stage.sight.is_beside.get() && pause && !r.contains(mouse, 0);
        stage.sight.is_beside.set(state.look(beside || still, now));
        self.beside.set(state);
        let moves = self.read(|s| s.floating == WhenFloating::FadeAndMove);
        if moves && floats && !busy && state.should_move(now) && !close(mouse) {
            self.move_aside(caret.into_iter().chain([mouse]).collect());
        }
    }

    /// Looks once for each window for a plain place.
    fn move_aside(&self, busy: Vec<(i32, i32)>) {
        let stage = &self.stage;
        let front = window::front_window().0 as isize;
        if front == 0 || self.moved_for.replace(front) == front || window::ours_in_front() {
            return;
        }
        let (r, far, margin) = (stage.body.shape(), stage.body.px(FAR), stage.body.px(12.0));
        let Some(area) = nearest(r, &window::work_areas()) else { return };
        pretend!(|d| d.sought.set(d.sought.get() + 1));
        let looks = std::thread::Builder::new().name("quiet place".into()).spawn(move || {
            let small = |v: i32| v / SMALLER;
            let Some((pixels, width)) = bars::picture_of(area, SMALLER) else { return };
            let size = (small(r.w + 2 * margin) as usize + 1, small(r.h + 2 * margin) as usize + 1);
            let place = |(x, y): (i32, i32)| (small(x - area.x), small(y - area.y));
            let busy: Vec<_> = busy.into_iter().map(place).collect();
            let from = place((r.x - margin, r.y - margin));
            if let Some((x, y)) = quiet_spot(&pixels, width, size, from, &busy, small(far)) {
                let spot = (area.x + x * SMALLER + margin, area.y + y * SMALLER + margin);
                hub::tell(News::QuietPlace { front, spot });
            }
        });
        diag::check(Problem::AwayStart, looks);
    }

    pub fn go_to_quiet_place(&self, front: isize, spot: (i32, i32)) {
        let stage = &self.stage;
        let same = window::front_window().0 as isize == front && self.moved_for.get() == front;
        if !same || !self.may_move() {
            return;
        }
        if is_beside(stage.body.shape(), window::cursor(), stage.body.px(CLOSE)) || stage.body.shape().contains(window::cursor(), 0) {
            return;
        }
        let (w, h) = stage.shape_size();
        self.beside.take();
        stage.sight.is_beside.set(false);
        self.travel.hop_to(keep_visible(Rect::new(spot.0, spot.1, w, h), &window::work_areas()));
    }

    /// The user's own choice always wins.
    pub fn moved_by_hand(&self) {
        self.moved_for.set(window::front_window().0 as isize);
        let shape = self.stage.body.shape();
        if let Some((app, spot)) = self.stage.sight.full(|f| (f.app.clone(), spot_in(shape, f.screen))) {
            self.write(|s| s.remember(&app, spot));
        }
    }

    // ---- Full screen ----

    fn look_for_full_screen(&self) {
        let full = self.read(|s| s.full);
        if full == WhenFull::Normal {
            return;
        }
        let sight = &self.stage.sight;
        let known = sight.full(|f| window::is_minimised(f.window));
        if can_wait(window::ours_in_front(), known) || self.stage.grip.is_moving() {
            return;
        }
        let r = self.stage.body.shape();
        let found = window::screen_at((r.x + r.w / 2, r.y + r.h / 2))
            .and_then(|s| bars::fills(s.all).map(|h| (h, s.all)))
            // In a title bar that is still to be seen it covers nothing.
            .filter(|(h, _)| full != WhenFull::Faint || !self.snap.stays_in_full_screen(h.0 as isize));
        if sight.full(|f| (f.window, f.screen)) == found.map(|(h, s)| (h.0 as isize, s)) {
            return self.ask_about_full_screen();
        }
        match found {
            Some((h, screen)) => {
                let app = match behind(h) {
                    Seen::App(p) => p.exe,
                    _ => "unknown".into(),
                };
                self.enter_full_screen(Full { window: h.0 as isize, app, screen, since: Instant::now() });
            }
            None => {
                self.snap.full_screen_is_over();
                sight.leave();
                self.announcer.close_card();
                self.leave_full_screen();
            }
        }
    }

    fn enter_full_screen(&self, full: Full) {
        let stage = &self.stage;
        let (screen, spot) = (full.screen, self.read(|s| s.spot(&full.app)));
        stage.sight.enter(full);
        self.snap.leave_seat();
        let to = full_screen_spot(self.floating_here(), screen, spot, stage.body.px(24.0));
        stage.show_look();
        stage.show_or_hide();
        if to != stage.body.shape() {
            self.travel.hop_to(to);
        }
        self.ask_about_full_screen();
    }

    /// Back to where it was before.
    fn leave_full_screen(&self) {
        self.stage.show_look();
        self.stage.show_or_hide();
        self.snap.return_to_place();
    }

    fn floating_here(&self) -> Rect {
        let body = &self.stage.body;
        let r = body.shape();
        let (w, h) = self.stage.shape_size();
        let x = if body.anchor() == Anchor::Left { r.x } else { r.x + r.w - w };
        Rect::new(x, r.y + r.h / 2 - h / 2, w, h)
    }

    /// A shortcut was used.
    pub fn show_for_a_moment(&self) {
        if self.stage.sight.is_full() {
            self.stage.sight.show_for_a_moment();
            self.stage.show_look();
            self.stage.show_or_hide();
        }
    }

    fn ask_about_full_screen(&self) {
        let timing = &self.stage.timing;
        let ask = self.read(|s| !s.asked && s.full == WhenFull::Faint);
        let running = timing.mode() == Mode::Timer && timing.state() == State::Running;
        if !ask || !running || !self.stage.sight.is_full() || self.announcer.has_card() {
            return;
        }
        self.write(|s| s.asked = true);
        self.stage.saved.save();
        let texts = [
            "Only notify me when time is up?",
            "CountLet will hide in full screen. You can change this in Settings.",
            "Keep showing",
            "Notify",
        ];
        self.announcer.show_card(texts, QUESTION_TIME, self.me.link(|a, answer| {
            if answer == Some(true) {
                a.write(|s| s.full = WhenFull::Notify);
                a.stage.saved.changed();
                a.stage.show_or_hide();
            }
        }));
    }

    /// Time is up while the widget is out of sight.
    pub fn note_time_up(&self) {
        let timing = &self.stage.timing;
        let notify = self.read(|s| s.full == WhenFull::Notify);
        if notify && self.stage.sight.is_full() && timing.mode() == Mode::Timer {
            let name = format!("Time is up: {} timer", short_length(timing.run_secs()));
            self.announcer.show_card([&name, "", "", "Start again"], NOTE_TIME, self.me.link(|a, again| {
                if again == Some(true) {
                    a.stage.timing.act(Action::Start);
                }
            }));
            self.announcer.keep_if_missed(name, format!("It ended at {}.", clock::text_at(clock::utc())));
        }
    }

    // ---- What the user chooses ----

    pub fn turn(&self, on: bool) {
        self.write(|s| s.on = on);
        self.snap.sync();
        self.sync();
        self.stage.saved.changed();
    }

    pub fn set_when_floating(&self, w: WhenFloating) {
        self.write(|s| s.floating = w);
        self.stage.saved.changed();
    }

    pub fn set_when_full(&self, w: WhenFull) {
        // Whoever finds the setting needs no question.
        self.write(|s| (s.full, s.asked) = (w, true));
        self.snap.sync();
        self.sync();
        self.stage.saved.changed();
    }
}

/// CountLet's own panel over a film changes nothing, also if the film steps aside for it.
/// `known` is whether the app that filled the screen is minimised now.
fn can_wait(ours_in_front: bool, known: Option<bool>) -> bool {
    ours_in_front && known != Some(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_end_of_a_film_is_seen_also_from_a_window_of_countlet() {
        assert!(can_wait(true, None), "the panel is no reason to begin");
        assert!(can_wait(true, Some(true)), "a game that minimised itself for the panel comes back");
        assert!(!can_wait(true, Some(false)), "closed, or no longer in full screen");
        assert!(!can_wait(false, None) && !can_wait(false, Some(true)) && !can_wait(false, Some(false)));
    }
}
