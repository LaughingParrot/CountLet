//! How the ring of the disc is drawn, and its colours. Every change is there at once.

use super::Page;
use crate::{
    parts::views::Views,
    signal::Me,
    widget::{ring::{design_of, drawn}, stage::Stage},
    win::shell,
    Live, RingRow, RingSet,
};
use countlet_core::settings::{Colour, Design, Ring, Stages};
use slint::{Color, ModelRc, VecModel};
use std::rc::Rc;

/// To choose from for a stage. The user can also type any other.
const PALETTE: [Colour; 8] = [
    [0x10, 0xb9, 0x81],
    [0x22, 0xc7, 0xe8],
    [0x3b, 0x92, 0xf6],
    [0x8b, 0x7b, 0xf5],
    [0xec, 0x5f, 0xb4],
    [0xf4, 0x3f, 0x5e],
    [0xf4, 0x7a, 0x30],
    [0xea, 0xaa, 0x14],
];

/// How much of the whole processor drawing it takes while time runs, in hundredths of a percent.
/// Measured with `looks::what_each_ring_costs`, see docs/PERFORMANCE.md.
fn cost(d: Design) -> u32 {
    match d {
        Design::Slice => 15,
        Design::Water => 16,
        Design::Orbit => 20,
        Design::Standard => 21,
        Design::Comet | Design::Seconds | Design::Aurora => 23,
        Design::Rainbow => 24,
        Design::Ticks | Design::Ripple => 26,
    }
}

fn row(d: Design) -> RingRow {
    let note = format!("{}.{:02}%", cost(d) / 100, cost(d) % 100);
    RingRow { design: design_of(d), name: d.name().into(), note: note.into() }
}

fn set(name: &str, colours: &[Colour]) -> RingSet {
    RingSet { name: name.into(), inks: ModelRc::new(VecModel::from(colours.iter().map(|c| drawn(*c)).collect::<Vec<_>>())) }
}

pub struct RingPage {
    me: Me<RingPage>,
    stage: Rc<Stage>,
    designs: ModelRc<RingRow>,
    palette: ModelRc<Color>,
}

impl RingPage {
    pub fn new(stage: Rc<Stage>) -> Rc<Self> {
        Rc::new_cyclic(|me| RingPage {
            me: Me::new(me),
            stage,
            designs: ModelRc::new(VecModel::from(Design::ALL.map(row).to_vec())),
            palette: ModelRc::new(VecModel::from(PALETTE.map(drawn).to_vec())),
        })
    }

    fn change(&self, change: impl FnOnce(&mut Ring)) {
        change(&mut self.stage.saved.settings().borrow_mut().ring);
        self.stage.show_look();
        self.stage.saved.changed();
    }

    /// The default or an offered one. A set becomes the user's own as soon as they change something in it.
    fn choose_set(&self, i: i32) {
        let Ok(i) = usize::try_from(i) else { return };
        match i.checked_sub(1) {
            None => self.change(|r| r.stages = None),
            Some(n) if n < Stages::OFFERED.len() => self.change(|r| r.stages = Some(Stages::OFFERED[n].1)),
            Some(_) => {}
        }
    }

    fn change_stages(&self, change: impl FnOnce(Stages) -> Stages) {
        self.change(|r| r.stages = r.stages.map(change));
    }
}

impl Page for RingPage {
    fn connect(&self, l: &Live<'_>) {
        l.set_ring_designs(self.designs.clone());
        l.set_ring_palette(self.palette.clone());
        l.on_choose_ring_design(self.me.link(|p, i| {
            if let Some(d) = crate::lists::at(&Design::ALL, i) {
                p.change(|r| r.design = d);
            }
        }));
        l.on_choose_ring_set(self.me.link(RingPage::choose_set));
        let end = self.me.link(|p, (stage, percent): (i32, i32)| {
            if let Ok(stage) = usize::try_from(stage) {
                p.change_stages(|s| s.with_end(stage, percent.clamp(0, 100) as u8));
            }
        });
        l.on_set_ring_end(move |stage, percent| end((stage, percent)));
        let ink = self.me.link(|p, (stage, c): (i32, Color)| {
            p.change_stages(|mut s| {
                if let Some(old) = usize::try_from(stage).ok().and_then(|i| s.colours.get_mut(i)) {
                    *old = [c.red(), c.green(), c.blue()];
                }
                s
            });
        });
        l.on_set_ring_colour(move |stage, c| ink((stage, c)));
        l.on_reset_ring(self.me.call(|p| p.change(|r| *r = Ring::default())));
    }

    fn fill(&self, views: &Views) {
        let ring = self.stage.saved.settings().borrow().ring;
        let mut sets = vec![set("Default", &[[0x10, 0xb9, 0x81]])];
        sets.extend(Stages::OFFERED.iter().map(|(name, s)| set(name, &s.colours)));
        let own = ring.stages.filter(|s| s.offered().is_none());
        sets.extend(own.map(|s| set("Your own", &s.colours)));
        let at = ring.stages.map_or(0, |s| 1 + s.offered().unwrap_or(Stages::OFFERED.len()));
        let sets = ModelRc::new(VecModel::from(sets));
        let (design, inks) = self.stage.ring();
        let (moves, what) = (shell::animations(), text(ring));
        views.each(|l| {
            l.set_ring_design(ring.design as i32);
            l.set_ring_sets(sets.clone());
            l.set_ring_set(at as i32);
            l.set_ring_text(what.as_str().into());
            l.set_ring_design_now(design);
            l.set_ring_inks(inks.clone());
            l.set_moves(moves);
        });
    }
}

/// Both in a few words.
fn text(r: Ring) -> String {
    let colours = match r.stages.map(Stages::offered) {
        None => "default colors",
        Some(Some(i)) => Stages::OFFERED[i].0,
        Some(None) => "your own colors",
    };
    format!("{}, {colours}. Seen while TickLet is a disc", r.design.name())
}
