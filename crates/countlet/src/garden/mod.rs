//! The plants that hold TickLet in the settings window, and the water below. The core calculates how they move; here
//! it is painted, and only while something moves. All of it exists only while that window is open.

mod canvas;
mod leaves;
mod painter;
mod scene;

use crate::{signal::Me, win::{clock, shell}, Plants, SettingsWindow};
use countlet_core::garden::{v, Garden, Place, SHORE};
use painter::Painter;
use scene::Words;
use slint::{ComponentHandle, ModelRc, Timer, TimerMode, VecModel};
use std::{cell::{Cell, RefCell}, rc::Rc, time::Duration};

/// The next picture of a movement.
const FRAME: Duration = Duration::from_millis(16);
/// The window has kept its size for that long.
const SETTLED: Duration = Duration::from_millis(120);

/// What the picture of the trees depends on.
#[derive(Clone, Copy, PartialEq)]
struct Ground {
    width: f32,
    words: f32,
    dark: bool,
    scale: f32,
    /// The second picture with the colours of autumn is needed.
    paused: bool,
}

pub struct Keeper {
    me: Me<Keeper>,
    ui: slint::Weak<SettingsWindow>,
    lively: bool,
    garden: RefCell<Option<Garden>>,
    painter: RefCell<Option<Painter>>,
    place: Cell<Option<(Place, f32)>>,
    /// The timer is paused.
    paused: Cell<bool>,
    /// The last one that was painted.
    ground: Cell<Option<Ground>>,
    soon: Timer,
    beat: Timer,
    last: Cell<Duration>,
}

impl Keeper {
    /// Plants everything in this window. Nothing if there are no plants at all.
    pub fn new(ui: &SettingsWindow) -> Option<Rc<Keeper>> {
        let lively = shell::plants()?;
        let k = Rc::new_cyclic(|me| Keeper {
            me: Me::new(me),
            ui: ui.as_weak(),
            lively,
            garden: RefCell::default(),
            painter: RefCell::default(),
            place: Cell::default(),
            paused: Cell::default(),
            ground: Cell::default(),
            soon: Timer::default(),
            beat: Timer::default(),
            last: Cell::default(),
        });
        let g = ui.global::<Plants>();
        g.set_lively(lively);
        g.on_widened(k.me.link(|k, _: f32| k.look_soon()));
        g.on_belongs(k.me.link(|k, p: crate::Perch| {
            k.belongs(Place { at: v(p.x, p.y), size: v(p.w, p.h), seated: p.seated }, p.shown, p.words);
        }));
        g.on_paused(k.me.link(Keeper::pause));
        let carried = k.me.link(|k, (x, y)| k.change(|g| g.carry(v(x, y))));
        g.on_carried(move |x, y| carried((x, y)));
        g.on_let_go(k.me.call(|k| k.change(Garden::let_go)));
        Some(k)
    }

    /// The colours or the size of the window may have changed.
    pub fn look_soon(&self) {
        // The window opens first, and the plants follow.
        let wait = if self.ground.get().is_some() { SETTLED } else { Duration::ZERO };
        self.soon.start(TimerMode::SingleShot, wait, self.me.call(Keeper::plant));
    }

    fn belongs(&self, place: Place, shown: bool, words: f32) {
        self.place.set(Some((place, words)));
        if self.lively && self.garden.borrow().is_some() {
            self.change(|g| g.set_place(place, shown));
        } else {
            let mut g = Garden::new(place, shown);
            g.set_paused(self.paused.get());
            g.finish_season();
            self.garden.replace(Some(g));
        }
        self.look_soon();
    }

    /// It gets autumn while the timer is paused.
    fn pause(&self, paused: bool) {
        self.paused.set(paused);
        if let Some(g) = self.garden.borrow_mut().as_mut() {
            g.set_paused(paused);
            if !self.lively {
                g.finish_season();
            }
        }
        // The other colours have to be there before the first leaf turns.
        if self.ground.get().is_some() {
            self.plant();
        }
    }

    fn change(&self, f: impl FnOnce(&mut Garden)) {
        if !self.lively {
            return;
        }
        if let Some(g) = self.garden.borrow_mut().as_mut() {
            f(g);
        }
        self.tell_place();
        self.go_on();
    }

    /// Where TickLet is, if it moves by itself.
    fn tell_place(&self) {
        let (ui, garden) = (self.ui.upgrade(), self.garden.borrow());
        let (Some(ui), Some(g)) = (ui, garden.as_ref()) else { return };
        let p = ui.global::<Plants>();
        p.set_x(g.at().x);
        p.set_y(g.at().y);
        p.set_flies(g.flies());
    }

    fn go_on(&self) {
        if self.lively && !self.beat.running() && self.painter.borrow().is_some() {
            self.last.set(clock::precise());
            self.beat.start(TimerMode::Repeated, FRAME, self.me.call(Keeper::frame));
        }
    }

    /// The trees and the leaves that stay, if they are not as they should be.
    fn plant(&self) {
        let (Some(ui), Some((_, words))) = (self.ui.upgrade(), self.place.get()) else { return };
        let Some(width) = self.width(&ui) else { return };
        let new = Ground { width, words, dark: ui.get_dark(), scale: ui.window().scale_factor(), paused: self.paused.get() || self.garden.borrow().as_ref().is_some_and(|g| g.autumn() > 0.0) };
        if self.ground.replace(Some(new)) != Some(new) {
            let mut painter = self.painter.borrow_mut();
            let painter = painter.get_or_insert_with(|| Painter::new(new.scale));
            painter.set_scale(new.scale);
            let p = ui.global::<Plants>();
            p.set_still(painter.still(width, self.words(new), new.dark, 0.0));
            p.set_turned(if new.paused { painter.still(width, self.words(new), new.dark, 1.0) } else { slint::Image::default() });
        }
        self.show();
        self.go_on();
    }

    /// Of the area beside the menu. Nothing while the window is minimised.
    fn width(&self, ui: &SettingsWindow) -> Option<f32> {
        Some(ui.get_ground_width()).filter(|w| *w > 1.0)
    }

    fn words(&self, g: Ground) -> Words {
        Words { from: v(g.words, 34.0), to: v(g.width, SHORE - 8.0) }
    }

    fn frame(&self) {
        let now = clock::precise();
        let passed = now.saturating_sub(self.last.replace(now));
        let width = self.ground.get().map(|g| g.width);
        let still = match self.garden.borrow_mut().as_mut() {
            Some(g) => {
                width.into_iter().for_each(|w| g.set_width(w));
                g.pass(passed.as_secs_f32());
                g.is_still()
            }
            None => true,
        };
        self.tell_place();
        self.show();
        if still {
            self.beat.stop();
            // Back in summer, the picture of autumn can go.
            self.look_soon();
        }
    }

    /// Paints everything that can move.
    fn show(&self) {
        let (Some(ui), Some(ground), Some((place, _))) = (self.ui.upgrade(), self.ground.get(), self.place.get()) else { return };
        let (garden, mut painter) = (self.garden.borrow(), self.painter.borrow_mut());
        let (Some(g), Some(painter)) = (garden.as_ref(), painter.as_mut()) else { return };
        let height = ui.window().size().height as f32 / ground.scale;
        let list = |all: Vec<_>| ModelRc::new(VecModel::from(all));
        let p = ui.global::<Plants>();
        p.set_land(list(painter.land(g, ground.width, self.words(ground))));
        p.set_under(list(painter.under(g, ground.width, height, ground.dark)));
        painter.autumn = g.autumn();
        let [behind, front] = painter.hold(g, &place);
        p.set_nest(behind);
        p.set_hold(front);
        p.set_autumn(g.autumn());
        p.set_edge(painter.edge(g, ground.width));
        p.set_rays(painter.rays(g, ground.width, ground.dark));
        p.set_depth(g.depth());
    }
}
