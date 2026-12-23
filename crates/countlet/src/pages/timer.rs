//! The timer: its length, its mode and its buttons.

use super::{boxes, Page, Place};
use crate::{
    parts::{saved::Saved, sounds::Sounds, views::Views},
    signal::Me,
    timing::Timing,
    widget::{hand::Hand, stage::Stage},
    win::clock,
    Live, WidgetState,
};
use countlet_core::{
    engine::{Action, Mode, View},
    settings::duration_from_parts,
    status::status,
};
use std::{cell::Cell, rc::Rc};

pub struct TimerPage {
    me: Me<TimerPage>,
    saved: Rc<Saved>,
    timing: Rc<Timing>,
    sounds: Rc<Sounds>,
    stage: Rc<Stage>,
    hand: Rc<Hand>,
    views: Rc<Views>,
    /// Hours, minutes and seconds exactly as typed, until the user leaves the boxes.
    typed: Cell<Option<(i32, i32, i32)>>,
    /// The mode to switch to once the user agrees to end the current run.
    asked_mode: Cell<Option<Mode>>,
}

pub fn mode_at(i: i32) -> Mode {
    if i == 1 {
        Mode::Stopwatch
    } else {
        Mode::Timer
    }
}

impl TimerPage {
    pub fn new(sounds: Rc<Sounds>, stage: Rc<Stage>, hand: Rc<Hand>, views: Rc<Views>) -> Rc<Self> {
        Rc::new_cyclic(|me| TimerPage {
            me: Me::new(me),
            saved: stage.saved.clone(),
            timing: stage.timing.clone(),
            sounds,
            stage,
            hand,
            views,
            typed: Cell::new(None),
            asked_mode: Cell::new(None),
        })
    }

    /// The live status. Runs each time the widget changes.
    pub fn show(&self, v: &View) {
        if !self.views.any_open() {
            return;
        }
        let s = status(v, self.timing.mode(), self.timing.run_secs(), clock::secs_of_day());
        self.views.each(|l| {
            l.set_title(s.title.as_str().into());
            l.set_detail(s.detail.as_str().into());
            l.set_short_detail(s.short_detail.as_str().into());
            l.set_fraction((v.fraction * 720.0).round() / 720.0);
            l.set_state(WidgetState::from(v.state));
        });
    }

    fn choose_mode(&self, m: Mode) {
        if m == self.timing.mode() {
            return;
        }
        if self.timing.is_under_way() {
            self.asked_mode.set(Some(m));
            self.views.fill();
        } else {
            self.timing.set_mode(m);
        }
    }

    fn type_length(&self, (h, m, s): (i32, i32, i32)) {
        self.typed.set(Some((h, m, s)));
        let part = |n: i32| n.max(0) as u32;
        self.timing.set_length(duration_from_parts(part(h), part(m), part(s)));
    }
}

impl Page for TimerPage {
    fn connect(&self, l: &Live<'_>) {
        l.on_toggle_run(self.me.call(|p| p.timing.start_or_pause()));
        l.on_restart(self.me.call(|p| p.timing.act(Action::Restart)));
        l.on_stop(self.me.call(|p| p.timing.act(Action::Stop)));
        l.on_choose_mode(self.me.link(|p, i| p.choose_mode(mode_at(i))));
        l.on_answer_mode(self.me.link(|p, yes| {
            if let (Some(m), true) = (p.asked_mode.take(), yes) {
                p.timing.set_mode(m);
            }
            p.views.fill();
        }));
        let f = self.me.link(TimerPage::type_length);
        l.on_type_duration(move |h, m, s| f((h, m, s)));
        l.on_end_duration(self.me.call(|p| {
            p.typed.set(None);
            p.views.fill();
        }));
        l.on_face_clicked(self.me.call(|p| {
            p.sounds.end_preview();
            p.hand.click();
        }));
        l.on_face_hovered(self.me.link(|p, on| p.hand.hover_face(on)));
    }

    fn fill(&self, views: &Views) {
        self.show(&self.timing.view());
        self.stage.show_face();
        let stopwatch = self.timing.mode() == Mode::Stopwatch;
        let secs = {
            let s = self.saved.settings().borrow();
            if stopwatch { s.stopwatch_every_secs } else { s.duration_secs }
        };
        let (hr, min, sec) = self.typed.get().unwrap_or(boxes(secs));
        views.each(|l| {
            l.set_stopwatch(stopwatch);
            l.set_hours(hr);
            l.set_minutes(min);
            l.set_seconds(sec);
            l.set_ask_mode(self.asked_mode.get().is_some());
        });
    }

    fn enter(&self, at: Place) {
        if at == Place::Settings {
            self.hand.hover_face(false);
        }
    }

    fn leave(&self, at: Place) {
        self.typed.set(None);
        self.asked_mode.set(None);
        if at == Place::Settings {
            self.hand.hover_face(false);
        }
    }
}
