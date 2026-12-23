//! Staying out of the way: fading beside the user's work, and full screen.

use crate::{
    app::App,
    diag,
    win::{bars, clock, hub::{self, News}, program::{behind, Seen}, toast, window},
    CardWindow,
};
use countlet_core::{
    away::{full_screen_spot, is_beside, quiet_spot, spot_in, Beside},
    engine::{Action, Mode, State},
    health::Problem,
    geometry::{keep_visible, nearest, Anchor, Rect},
    settings::{WhenFloating, WhenFull},
};
use slint::{ComponentHandle, PhysicalPosition, Timer, TimerMode};
use std::{
    cell::{Cell, RefCell},
    time::{Duration, Instant},
};

const LOOK: Duration = Duration::from_millis(400);
/// So long it stays fully visible after full screen has started.
const FULL_FADE: Duration = Duration::from_secs(3);
/// So long a shortcut brings it back.
const SHOWN: Duration = Duration::from_millis(1300);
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

/// The app that fills the widget's screen.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Full {
    window: isize,
    app: String,
    screen: Rect,
    since: Instant,
}

#[derive(Default)]
pub struct Away {
    look: Timer,
    full: RefCell<Option<Full>>,
    beside: Cell<Beside>,
    is_beside: Cell<bool>,
    /// The window for which the widget has moved already, or where the user has put it by hand.
    moved_for: Cell<isize>,
    /// Shown fully until then, after a shortcut.
    shown_until: Cell<Option<Instant>>,
    card: RefCell<Option<CardWindow>>,
    card_end: Timer,
    /// Goes to the notification centre if nobody answers the card.
    missed: RefCell<Option<[String; 2]>>,
}

impl Away {
    pub fn stop(&self) {
        self.look.stop();
        self.full.take();
        self.is_beside.set(false);
        self.beside.take();
    }
}

impl App {
    fn away_is_on(&self) -> bool {
        self.settings().borrow().away.on
    }

    pub fn away_needs_front(&self) -> bool {
        self.away_is_on()
    }

    /// Runs only while the switch is on.
    pub fn sync_away(&self) {
        if self.away_is_on() {
            if !self.away.look.running() {
                let f = self.link(|a, ()| a.look_around());
                self.away.look.start(TimerMode::Repeated, LOOK, move || f(()));
            }
        } else {
            let was_full = self.away.full.borrow().is_some();
            self.away.stop();
            self.close_card();
            if was_full {
                self.leave_full_screen();
            }
        }
        self.show_look();
        self.show_or_hide();
    }

    pub fn away_front_changed(&self) {
        if self.away_is_on() {
            self.look_for_full_screen();
        }
    }

    pub fn full_screen_here(&self) -> bool {
        self.away.full.borrow().is_some()
    }

    fn look_around(&self) {
        self.look_for_full_screen();
        self.look_beside();
        self.show_look();
        self.show_or_hide();
    }

    // ---- Beside the user's work ----

    fn look_beside(&self) {
        let floats = !self.snap.is_seated() && !self.full_screen_here() && !self.is_dragging() && !self.is_hidden();
        let now = clock::now();
        let r = self.shape();
        let mouse = window::cursor();
        let busy = clock::since_input() < WORKING;
        let caret = if floats && busy { window::caret() } else { None };
        let close = |p| is_beside(r, p, self.px(CLOSE));
        let beside = floats && busy && (close(mouse) || caret.is_some_and(close)) && !r.contains(mouse, 0);
        let mut state = self.away.beside.get();
        // A short pause in the work keeps it faint, so it does not blink with every thought.
        let pause = !busy && clock::since_input() < THINKING;
        let still = floats && self.away.is_beside.get() && pause && !r.contains(mouse, 0);
        self.away.is_beside.set(state.look(beside || still, now));
        self.away.beside.set(state);
        let moves = self.settings().borrow().away.floating == WhenFloating::FadeAndMove;
        if moves && floats && !busy && state.should_move(now) && !close(mouse) {
            self.move_aside(caret.into_iter().chain([mouse]).collect());
        }
    }

    /// Looks once for each window for a plain place.
    fn move_aside(&self, busy: Vec<(i32, i32)>) {
        let front = window::front_window().0 as isize;
        if front == 0 || self.away.moved_for.replace(front) == front || window::ours_in_front() {
            return;
        }
        let (r, far, margin) = (self.shape(), self.px(FAR), self.px(12.0));
        let Some(area) = nearest(r, &window::work_areas()) else { return };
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
        let same = window::front_window().0 as isize == front && self.away.moved_for.get() == front;
        if !same || self.is_dragging() || self.snap.is_seated() || self.full_screen_here() {
            return;
        }
        if is_beside(self.shape(), window::cursor(), self.px(CLOSE)) || self.shape().contains(window::cursor(), 0) {
            return;
        }
        let (w, h) = self.shape_size();
        self.away.beside.take();
        self.away.is_beside.set(false);
        self.hop_to(keep_visible(Rect::new(spot.0, spot.1, w, h), &window::work_areas()));
    }

    /// The user's own choice always wins.
    pub fn moved_by_hand(&self) {
        self.away.moved_for.set(window::front_window().0 as isize);
        let screen = self.away.full.borrow().as_ref().map(|f| (f.app.clone(), f.screen));
        if let Some((app, screen)) = screen {
            let spot = spot_in(self.shape(), screen);
            self.settings().borrow_mut().away.remember(&app, spot);
        }
    }

    // ---- Full screen ----

    fn look_for_full_screen(&self) {
        let known = self.away.full.borrow().as_ref().map(|f| window::is_minimised(f.window));
        if can_wait(window::ours_in_front(), known) || self.is_dragging() {
            return;
        }
        let r = self.shape();
        let found = window::screen_at((r.x + r.w / 2, r.y + r.h / 2))
            .and_then(|s| bars::fills(s.all).map(|h| (h, s.all)));
        let known = self.away.full.borrow().as_ref().map(|f| (f.window, f.screen));
        if known == found.map(|(h, s)| (h.0 as isize, s)) {
            return self.ask_about_full_screen();
        }
        match found {
            Some((h, screen)) => {
                let app = match behind(h) {
                    Seen::App(p) => p.exe,
                    _ => "unknown".into(),
                };
                let full = Full { window: h.0 as isize, app, screen, since: Instant::now() };
                self.enter_full_screen(full);
            }
            None => {
                self.away.full.take();
                self.close_card();
                self.leave_full_screen();
            }
        }
    }

    fn enter_full_screen(&self, full: Full) {
        let (screen, app) = (full.screen, full.app.clone());
        self.away.full.replace(Some(full));
        let spot = self.settings().borrow().away.spot(&app);
        self.leave_seat();
        let r = self.floating_here();
        let to = full_screen_spot(r, screen, spot, self.px(24.0));
        self.show_look();
        self.show_or_hide();
        if to != self.shape() {
            self.hop_to(to);
        }
        self.ask_about_full_screen();
    }

    /// Back to where it was before.
    fn leave_full_screen(&self) {
        self.show_look();
        self.show_or_hide();
        self.return_to_place();
    }

    /// With Notify only, a timer is out of sight until it ends.
    pub fn is_hidden_by_full_screen(&self) -> bool {
        let silent = self.settings().borrow().alert_sound.is_none();
        self.full_screen_here()
            && self.settings().borrow().away.full == WhenFull::Notify
            && self.mode() == Mode::Timer
            && !self.is_shown_for_a_moment()
            // Without a sound, the red alert shows that time is up.
            && !(silent && self.view().state == State::TimeUp)
    }

    fn is_shown_for_a_moment(&self) -> bool {
        self.away.shown_until.get().is_some_and(|t| Instant::now() < t)
    }

    /// A shortcut was used.
    pub fn show_for_a_moment(&self) {
        if self.full_screen_here() {
            self.away.shown_until.set(Some(Instant::now() + SHOWN));
            self.show_look();
            self.show_or_hide();
        }
    }

    pub fn is_faint(&self) -> bool {
        let full = self.away.full.borrow().as_ref().is_some_and(|f| f.since.elapsed() >= FULL_FADE);
        (full && !self.is_shown_for_a_moment()) || self.away.is_beside.get()
    }

    // ---- Cards ----

    fn ask_about_full_screen(&self) {
        let ask = {
            let s = self.settings().borrow();
            !s.away.asked && s.away.full == WhenFull::Faint
        };
        let running = self.mode() == Mode::Timer && self.view().state == State::Running;
        if !ask || !running || !self.full_screen_here() || self.away.card.borrow().is_some() {
            return;
        }
        self.settings().borrow_mut().away.asked = true;
        self.save();
        let texts = [
            "Only notify me when time is up?",
            "Countlet will hide in full screen. You can change this in Settings.",
            "Keep showing",
            "Notify",
        ];
        self.show_card(texts, QUESTION_TIME, |a, yes| {
            if yes {
                a.settings().borrow_mut().away.full = WhenFull::Notify;
                a.changed();
                a.show_or_hide();
            }
        });
    }

    /// Time is up while the widget is out of sight.
    pub fn note_time_up(&self) {
        let notify = self.settings().borrow().away.full == WhenFull::Notify;
        if notify && self.full_screen_here() && self.mode() == Mode::Timer {
            let name = format!("Time is up: {} timer", countlet_core::status::short_length(self.run_secs()));
            self.show_card([&name, "", "", "Start again"], NOTE_TIME, |a, again| {
                if again {
                    a.act(Action::Start);
                }
            });
            let when = format!("It ended at {}.", crate::rings::time_at(clock::utc()));
            self.away.missed.replace(Some([name, when]));
        }
    }

    pub fn is_card_open(&self) -> bool {
        self.away.card.borrow().is_some()
    }

    /// Also while the switch for moving away is off.
    pub fn screen_is_full(&self) -> bool {
        self.full_screen_here() || window::screen_at((0, 0)).is_some_and(|s| bars::fills(s.all).is_some())
    }

    pub fn show_card(&self, texts: [&str; 4], time: Duration, then: impl Fn(&App, bool) + 'static) {
        self.close_card();
        let Ok(c) = window::quietly(CardWindow::new) else { return };
        let [name, detail, first, second] = texts.map(Into::into);
        c.set_dark(self.is_dark());
        c.set_name(name);
        c.set_detail(detail);
        c.set_first(first);
        c.set_second(second);
        let f = self.link(move |a: &App, answer: i32| {
            a.close_card();
            then(a, answer == 1);
        });
        c.on_answered(f);
        // Otherwise on the main screen, above the taskbar.
        let full = self.away.full.borrow().as_ref().map(|f| f.screen);
        let screen = full.or_else(|| window::work_areas().first().copied()).unwrap_or(self.shape());
        let scale = window::scale_at((screen.x + screen.w / 2, screen.y + screen.h / 2));
        let px = |v: f32| (v * scale).round() as i32;
        let (w, h) = (px(350.0), px(if c.get_detail().is_empty() { 128.0 } else { 170.0 }));
        let spot = (screen.x + screen.w - w - px(24.0), screen.y + screen.h - h - px(24.0));
        c.window().set_position(PhysicalPosition::new(spot.0, spot.1));
        if c.show().is_err() {
            return;
        }
        let weak = c.as_weak();
        let _ = slint::spawn_local(async move {
            use slint::winit_030::WinitWindowAccessor;
            let Some(c) = weak.upgrade() else { return };
            if c.window().winit_window().await.is_ok() {
                if let Some(h) = window::handle(c.window()) {
                    window::make_floating(h, false);
                    window::round_corners(h);
                    window::move_to(h, spot.0, spot.1);
                }
            }
        });
        self.away.card.replace(Some(c));
        let f = self.link(|a, ()| {
            let missed = a.away.missed.take();
            a.close_card();
            if let Some([title, text]) = missed.filter(|_| toast::is_ready()) {
                let note = toast::Note { tag: "missed", title: &title, text: &text, buttons: ["", ""], silent: true };
                let _ = toast::show(&note);
            }
        });
        self.away.card_end.start(TimerMode::SingleShot, time, move || f(()));
    }

    fn close_card(&self) {
        self.away.missed.take();
        self.away.card_end.stop();
        if let Some(c) = self.away.card.take() {
            let _ = c.hide();
            // It may be running the code that closes it.
            Timer::single_shot(Duration::ZERO, move || drop(c));
        }
    }

    // ---- What the user chooses ----

    pub fn set_move_away(&self, on: bool) {
        self.settings().borrow_mut().away.on = on;
        self.sync_snap();
        self.sync_away();
        self.changed();
    }

    pub fn set_when_floating(&self, i: i32) {
        self.settings().borrow_mut().away.floating = if i == 1 { WhenFloating::FadeAndMove } else { WhenFloating::Fade };
        self.changed();
    }

    pub fn set_when_full(&self, i: i32) {
        {
            let mut s = self.settings().borrow_mut();
            s.away.full = if i == 1 { WhenFull::Notify } else { WhenFull::Faint };
            // Whoever finds the setting needs no question.
            s.away.asked = true;
        }
        self.show_or_hide();
        self.changed();
    }

    fn floating_here(&self) -> Rect {
        let r = self.shape();
        let (w, h) = self.shape_size();
        let edge = if self.anchor() == Anchor::Left { r.x } else { r.x + r.w - w };
        Rect::new(edge, r.y + r.h / 2 - h / 2, w, h)
    }
}

/// Countlet's own panel over a film changes nothing, also if the film steps aside for it.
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
