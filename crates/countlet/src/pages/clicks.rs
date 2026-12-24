//! What each click on the widget does.

use super::{strings, timer::mode_at, Page, Place};
use crate::{
    lists::{at, put},
    parts::{saved::Saved, views::Views},
    signal::Me,
    ClickCell, ClickRow, Live,
};
use countlet_core::{
    clicks::{Click, ClickSetup, ClickTable, Column, Keep},
    engine::Mode,
};
use slint::{ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

const UNDO_TIME: Duration = Duration::from_secs(5);

pub struct ClicksPage {
    me: Me<ClicksPage>,
    saved: Rc<Saved>,
    views: Rc<Views>,
    stopwatch_tab: Cell<bool>,
    asked_keep: Cell<bool>,
    /// The setup before the last reset, and what to call that.
    undo: RefCell<Option<(ClickSetup, &'static str)>>,
    undo_end: Timer,
    rows: Rc<VecModel<ClickRow>>,
    cells: RefCell<Vec<Rc<VecModel<ClickCell>>>>,
}

impl ClicksPage {
    pub fn new(saved: Rc<Saved>, views: Rc<Views>) -> Rc<Self> {
        Rc::new_cyclic(|me| ClicksPage {
            me: Me::new(me),
            saved,
            views,
            stopwatch_tab: Cell::new(false),
            asked_keep: Cell::new(false),
            undo: RefCell::new(None),
            undo_end: Timer::default(),
            rows: Rc::default(),
            cells: RefCell::default(),
        })
    }

    /// The mode whose actions are shown.
    fn mode(&self) -> Mode {
        mode_at(self.stopwatch_tab.get().into())
    }

    fn fill_table(&self) {
        let s = self.saved.settings().borrow();
        let table = s.clicks.table(self.mode());
        let mut cells = self.cells.borrow_mut();
        cells.resize_with(Click::ALL.len(), Rc::default);
        for (i, click) in Click::ALL.into_iter().enumerate() {
            for (j, col) in Column::ALL.into_iter().enumerate() {
                let action = col.actions().iter().position(|a| *a == table.cell(click, col)).map_or(-1, |i| i as i32);
                put(&cells[i], j, ClickCell { action, is_changed: table.is_changed(click, col) });
            }
            let is_changed = Column::ALL.iter().any(|c| table.is_changed(click, *c));
            put(&self.rows, i, ClickRow { name: click.name().into(), keys: keys(click), cells: cells[i].clone().into(), is_changed });
        }
    }

    fn choose_per_mode(&self, on: bool) {
        self.undo.take();
        {
            let mut s = self.saved.settings().borrow_mut();
            if on && !s.clicks.per_mode {
                s.clicks.use_per_mode();
            } else if !on && s.clicks.needs_choice() {
                self.asked_keep.set(true);
            } else if !on && s.clicks.per_mode {
                s.clicks.use_all_modes(Keep::Timer);
            }
        }
        self.saved.changed();
    }

    fn reset_clicks(&self, both: bool) {
        let mode = self.mode();
        let per_mode = self.saved.settings().borrow().clicks.per_mode;
        let text = match (per_mode, both, mode) {
            (false, ..) => "Defaults restored",
            (_, true, _) => "Both profiles reset",
            (_, _, Mode::Timer) => "Timer reset",
            (_, _, Mode::Stopwatch) => "Stopwatch reset",
        };
        self.reset(text, |s| {
            *s.table_mut(mode) = ClickTable::default();
            if both {
                *s.table_mut(Mode::Timer) = ClickTable::default();
                *s.table_mut(Mode::Stopwatch) = ClickTable::default();
            }
        });
    }

    /// Changes the click setup and offers Undo for a few seconds.
    fn reset(&self, text: &'static str, change: impl FnOnce(&mut ClickSetup)) {
        {
            let mut s = self.saved.settings().borrow_mut();
            self.undo.replace(Some((s.clicks, text)));
            change(&mut s.clicks);
        }
        self.undo_end.start(TimerMode::SingleShot, UNDO_TIME, self.me.call(|p| {
            p.undo.take();
            p.views.fill();
        }));
        self.saved.changed();
    }
}

/// Each key of the click by itself.
pub fn keys(click: Click) -> ModelRc<SharedString> {
    strings(click.name().split(" + ").map(str::to_owned))
}

impl Page for ClicksPage {
    fn connect(&self, l: &Live<'_>) {
        l.set_clicks(self.rows.clone().into());
        let names = |col: Column| strings(col.actions().iter().map(|a| a.name().to_owned()));
        l.set_click_choices(ModelRc::new(VecModel::from(Column::ALL.map(names).to_vec())));
        let f = self.me.link(|p, (r, c, action): (i32, i32, i32)| {
            let (Some(click), Some(col)) = (at(&Click::ALL, r), at(&Column::ALL, c)) else { return };
            let Some(action) = at(col.actions(), action) else { return };
            let mode = p.mode();
            p.saved.settings().borrow_mut().clicks.table_mut(mode).set(click, col, action);
            p.undo.take();
            p.saved.changed();
        });
        l.on_choose_click(move |r, c, action| f((r, c, action)));
        l.on_reset_row(self.me.link(|p, r: i32| {
            let Some(click) = at(&Click::ALL, r) else { return };
            let mode = p.mode();
            p.reset("Actions reset", |s| s.table_mut(mode).reset_row(click));
        }));
        l.on_reset_clicks(self.me.link(|p, both| p.reset_clicks(both == 1)));
        l.on_choose_per_mode(self.me.link(ClicksPage::choose_per_mode));
        l.on_choose_tab(self.me.link(|p, i| {
            p.stopwatch_tab.set(i == 1);
            p.views.fill();
        }));
        l.on_answer_keep(self.me.link(|p, i| {
            p.asked_keep.set(false);
            if i > 0 {
                p.undo.take();
                p.saved.settings().borrow_mut().clicks.use_all_modes(if i == 1 { Keep::Timer } else { Keep::Stopwatch });
            }
            p.saved.changed();
        }));
        l.on_undo(self.me.call(|p| {
            if let Some((before, _)) = p.undo.take() {
                p.saved.settings().borrow_mut().clicks = before;
            }
            p.saved.changed();
        }));
    }

    fn fill(&self, views: &Views) {
        self.fill_table();
        let per_mode = self.saved.settings().borrow().clicks.per_mode;
        let undo = self.undo.borrow().as_ref().map_or("", |u| u.1);
        views.each(|l| {
            l.set_per_mode(per_mode);
            l.set_click_tab(self.stopwatch_tab.get().into());
            l.set_ask_keep(self.asked_keep.get());
            l.set_undo_text(undo.into());
        });
    }

    fn enter(&self, at: Place) {
        if at == Place::Settings {
            self.stopwatch_tab.set(self.saved.settings().borrow().mode == Mode::Stopwatch);
        }
    }

    fn leave(&self, _: Place) {
        self.asked_keep.set(false);
        self.undo.take();
        self.undo_end.stop();
    }
}
