//! The timer: its length, its mode and its buttons.

use super::{
    boxes,
    questions::{Question, Questions},
    Page, Place,
};
use crate::{
    parts::{saved::Saved, sounds::Sounds, views::Views},
    signal::Me,
    timing::Timing,
    widget::{hand::Hand, stage::Stage},
    win::clock,
    Live, WidgetState,
};
use countlet_core::{
    ahead::{Shows, Target},
    engine::{Action, Mode, View},
    settings::{duration_from_parts, MAX_ALERT_SECS},
    status::{length_text, status, tracking_text, Around},
};
use std::{cell::Cell, rc::Rc};

pub struct TimerPage {
    me: Me<TimerPage>,
    saved: Rc<Saved>,
    timing: Rc<Timing>,
    sounds: Rc<Sounds>,
    stage: Rc<Stage>,
    hand: Rc<Hand>,
    questions: Rc<Questions>,
    views: Rc<Views>,
    /// Hours, minutes and seconds exactly as typed, until the user leaves the boxes. They count only while the length is
    /// still this one: the wheel over TickLet may change it meanwhile.
    typed: Cell<Option<(Parts, u32)>>,
    /// The length in the boxes, and how often it has changed other than by typing.
    boxed: Cell<(u32, i32)>,
    /// The question whether something may end the current run.
    asked: Cell<Option<u32>>,
}

/// Hours, minutes and seconds.
type Parts = (i32, i32, i32);

pub fn mode_at(i: i32) -> Mode {
    if i == 1 {
        Mode::Stopwatch
    } else {
        Mode::Timer
    }
}

fn typed_secs((h, m, s): Parts) -> u32 {
    let part = |n: i32| n.max(0) as u32;
    duration_from_parts(part(h), part(m), part(s))
}

impl TimerPage {
    pub fn new(
        sounds: Rc<Sounds>,
        stage: Rc<Stage>,
        hand: Rc<Hand>,
        questions: Rc<Questions>,
        views: Rc<Views>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|me| TimerPage {
            me: Me::new(me),
            saved: stage.saved.clone(),
            timing: stage.timing.clone(),
            sounds,
            stage,
            hand,
            questions,
            views,
            typed: Cell::new(None),
            boxed: Cell::default(),
            asked: Cell::new(None),
        })
    }

    /// The live status. Runs each time the widget changes.
    pub fn show(&self, v: &View) {
        if !self.timing.is_under_way() {
            // The run has ended by itself, so nobody has to agree to that.
            if let Some(n) = self.asked.take() {
                self.questions.withdraw(n);
            }
        }
        if !self.views.any_open() {
            return;
        }
        let (now, clock) = (clock::utc(), clock::secs_of_day());
        let around = {
            let s = self.saved.settings().borrow();
            Around {
                disc: self.stage.wants_disc(),
                hidden: !s.ticklet,
                quiet: s.health.is_paused(now),
                tracking: tracking_text(s.tracks(now), now, clock),
            }
        };
        let s = match self.timing.target() {
            Some(t) => t.status(v, clock, &around),
            None => status(v, self.timing.mode(), self.timing.run_secs(), clock, &around),
        };
        self.views.each(|l| {
            l.set_title(s.title.as_str().into());
            l.set_detail(s.detail.as_str().into());
            l.set_aside(s.aside.into());
            l.set_left(s.time.as_str().into());
            l.set_fraction((v.fraction * 720.0).round() / 720.0);
            l.set_state(WidgetState::from(v.state));
        });
    }

    /// The place in the list: timer, stopwatch, and the two reminders to count down to.
    fn mode(&self) -> i32 {
        match self.saved.settings().borrow().shows {
            Shows::Own => i32::from(self.timing.mode() == Mode::Stopwatch),
            Shows::Regular => 2,
            Shows::Break => 3,
        }
    }

    fn choose_mode(&self, i: i32) {
        if i == self.mode() {
            return;
        }
        let shows = match i {
            2 => Shows::Regular,
            3 => Shows::Break,
            _ => Shows::Own,
        };
        self.once_nothing_runs("Switching the mode ends it.", "Stop and switch", move |p| {
            if shows == Shows::Own && p.timing.mode() != mode_at(i) {
                p.timing.set_mode(mode_at(i));
            }
            p.timing.show(shows);
        });
    }

    /// Does it at once, or after the user has agreed that the current run ends.
    fn once_nothing_runs(&self, why: &str, agree: &str, then: impl Fn(&TimerPage) + 'static) {
        if !self.timing.is_under_way() {
            return then(self);
        }
        let title = match self.timing.mode() {
            Mode::Timer => "Stop the current timer?",
            Mode::Stopwatch => "Stop the current stopwatch?",
        };
        let answered = self.me.link(move |p: &TimerPage, yes| {
            p.asked.set(None);
            p.typed.set(None);
            if yes {
                p.timing.end();
                then(p);
            }
        });
        self.asked.set(Some(self.questions.ask_either(Question::new(title, why, agree), answered)));
    }

    /// A running timer keeps its length until the user agrees to end it. A stopwatch loses nothing.
    fn keeps_its_length(&self) -> bool {
        self.timing.mode() == Mode::Timer && self.timing.is_under_way()
    }

    fn type_length(&self, parts: Parts) {
        if self.keeps_its_length() {
            self.typed.set(Some((parts, self.length())));
            self.views.fill();
        } else {
            self.typed.set(Some((parts, typed_secs(parts))));
            self.timing.set_length(typed_secs(parts));
        }
    }

    /// What the user is typing, unless the length has changed since.
    fn typed(&self) -> Option<Parts> {
        self.typed.get().filter(|(_, length)| *length == self.length()).map(|(parts, _)| parts)
    }

    /// The user has left the boxes, or pressed Enter.
    fn end_typing(&self) {
        let Some(typed) = self.typed().map(typed_secs) else { return };
        let same = typed == self.length();
        if !same && self.keeps_its_length() {
            // The boxes show the new length while the question is open.
            return self.once_nothing_runs("Changing the duration ends it.", "Stop and change", move |p| p.timing.set_length(typed));
        }
        self.typed.set(None);
        if !same {
            self.timing.set_length(typed);
        }
        self.views.fill();
    }

    /// The length that the user has set for this mode.
    fn length(&self) -> u32 {
        let s = self.saved.settings().borrow();
        if self.timing.mode() == Mode::Stopwatch { s.stopwatch_every_secs } else { s.duration_secs }
    }
}

impl Page for TimerPage {
    fn connect(&self, l: &Live<'_>) {
        l.on_toggle_run(self.me.call(|p| p.timing.start_or_pause()));
        l.on_restart(self.me.call(|p| p.timing.act(Action::Restart)));
        l.on_stop(self.me.call(|p| p.timing.act(Action::Stop)));
        l.on_choose_mode(self.me.link(|p, i| p.choose_mode(i)));
        let f = self.me.link(TimerPage::type_length);
        l.on_type_duration(move |h, m, s| f((h, m, s)));
        l.on_end_duration(self.me.call(TimerPage::end_typing));
        l.on_face_clicked(self.me.call(|p| {
            p.sounds.end_trying();
            p.hand.click();
        }));
        l.on_set_alert(self.me.link(|p, n: i32| p.timing.set_alert(n.clamp(1, MAX_ALERT_SECS.into()) as u8)));
        l.on_choose_time_up(self.me.link(|p, i: i32| p.timing.set_restarts(i == 1)));
        l.on_set_scrolls(self.me.link(|p, on| p.timing.set_scrolls(on)));
        l.on_face_hovered(self.me.link(|p, on| p.hand.hover_face(on)));
    }

    fn fill(&self, views: &Views) {
        self.show(&self.timing.shown());
        self.stage.show_face();
        let (stopwatch, mode, waits) = (self.timing.is_stopwatch(), self.mode(), self.timing.target().is_some());
        let reminder = Target::of(&self.saved.settings().borrow(), clock::utc());
        let every = reminder.map_or_else(String::new, |t| format!("Every {}", length_text(t.each)));
        let typed = self.typed();
        let (hr, min, sec) = typed.unwrap_or(boxes(self.length()));
        let (was, turn) = self.boxed.get();
        let turn = if typed.is_none() && was != self.length() { turn.wrapping_add(1) } else { turn };
        self.boxed.set((self.length(), turn));
        let (alert, restarts, scrolls) = {
            let s = self.saved.settings().borrow();
            (s.alert_secs, s.restarts, s.scrolls)
        };
        views.each(|l| {
            l.set_stopwatch(stopwatch);
            l.set_mode(mode);
            l.set_to_reminder(waits);
            l.set_reminder_every(every.as_str().into());
            l.set_reminder_off(reminder.is_some_and(|t| t.lacks.is_some()));
            l.set_hours(hr);
            l.set_minutes(min);
            l.set_seconds(sec);
            l.set_length_turn(turn);
            l.set_alert_secs(alert.into());
            l.set_scrolls(scrolls);
            l.set_time_up(restarts.into());
        });
    }

    fn enter(&self, _: Place) {
        self.hand.hover_face(false);
    }

    fn leave(&self, _: Place) {
        self.typed.set(None);
        self.asked.set(None);
        self.hand.hover_face(false);
    }
}
