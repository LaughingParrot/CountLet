//! TickLet on the screen and in the settings window, the theme, and starting with Windows.

use super::Page;
use crate::{
    diag,
    parts::{message::Speaker, saved::Saved, views::Views},
    signal::Me,
    widget::{hand::Hand, stage::Stage},
    win::{choose, dialog, startup, window},
    GroundRow, Live,
};
use countlet_core::{
    health::Problem,
    settings::{Ground, Shape, SnappedLook, Theme},
};
use slint::{ModelRc, VecModel};
use std::rc::Rc;

pub struct LooksPage {
    me: Me<LooksPage>,
    saved: Rc<Saved>,
    stage: Rc<Stage>,
    hand: Rc<Hand>,
    views: Rc<Views>,
}

impl LooksPage {
    pub fn new(stage: Rc<Stage>, hand: Rc<Hand>, views: Rc<Views>) -> Rc<Self> {
        Rc::new_cyclic(|me| LooksPage { me: Me::new(me), saved: stage.saved.clone(), stage, hand, views })
    }

    fn choose_ground(&self, i: i32) {
        let offered = Ground::OFFERED.len() as i32;
        if i > offered {
            if let Some(owner) = self.views.settings_in_view() {
                let now = self.stage.ground();
                choose::colour(owner, [now.red(), now.green(), now.blue()]);
            }
            return;
        }
        self.stage.choose_ground(Ground::OFFERED.get(i as usize).map_or(Ground::Theme, |(_, c)| Ground::Colour(*c)));
    }

    fn set_startup(&self, on: bool) {
        let done = startup::set(on).map_err(std::io::Error::from);
        let failed = diag::check(Problem::StartupSet, done).is_none();
        self.views.fill();
        if failed {
            self.stage.say("Windows didn't allow this change");
        }
    }
}

/// The colours to choose from, and which of them it is. The last one is the user's own.
fn grounds(now: Ground) -> (ModelRc<GroundRow>, i32) {
    let row = |name: &str, [r, g, b]: [u8; 3]| GroundRow { name: name.into(), colour: slint::Color::from_rgb_u8(r, g, b) };
    let mut rows: Vec<_> = Ground::OFFERED.iter().map(|(name, c)| row(name, *c)).collect();
    let offered = Ground::OFFERED.iter().position(|(_, c)| now == Ground::Colour(*c));
    let own = match now {
        Ground::Colour(c) if offered.is_none() => Some(c),
        _ => None,
    };
    rows.push(row("Like the theme", Ground::NEAR_BLACK));
    rows.push(row("Your own colour", own.unwrap_or([0x5a, 0x61, 0x70])));
    let at = offered.unwrap_or(if own.is_some() { rows.len() - 1 } else { rows.len() - 2 });
    (ModelRc::new(VecModel::from(rows)), at as i32)
}

impl Page for LooksPage {
    fn connect(&self, l: &Live<'_>) {
        l.on_choose_shape(self.me.link(|p, i| {
            if (p.saved.settings().borrow().shape as i32) != i {
                p.hand.switch_shape();
            }
        }));
        l.on_set_ticklet_size(self.me.link(|p, n| p.hand.resize(n)));
        l.on_choose_snapped_look(self.me.link(|p, i| {
            p.hand.choose_snapped_look(if i == 1 { SnappedLook::Minimal } else { SnappedLook::Battery });
        }));
        l.on_choose_ground(self.me.link(LooksPage::choose_ground));
        l.on_choose_theme(self.me.link(|p, i: i32| {
            let theme = [Theme::System, Theme::Light, Theme::Dark][i.clamp(0, 2) as usize];
            p.saved.settings().borrow_mut().theme = theme;
            p.stage.show_look();
            p.saved.changed();
        }));
        l.on_turn_ticklet(self.me.link(|p, on| p.saved.set(|s| s.ticklet = on)));
        l.on_place_seat(self.me.link(|p, at: i32| p.saved.set(|s| s.seat_in_settings = u8::try_from(at).ok().filter(|n| *n <= 100))));
        l.on_face_placed(|x, y, w, h| dialog::keep_free([x, y, w, h]));
        l.on_open_page(self.me.link(|p, page| p.views.open_page(page)));
        l.on_set_startup(self.me.link(LooksPage::set_startup));
        l.on_set_hide_in_captures(self.me.link(|p, on| {
            p.saved.set(|s| s.privacy.hide_in_captures = on);
            window::hide_in_captures(on);
        }));
        l.on_set_hide_names(self.me.link(|p, on| p.saved.set(|s| s.privacy.hide_names = on)));
        l.on_open_settings(self.me.call(|p| p.views.open_settings()));
        l.on_quit(|| {
            let _ = slint::quit_event_loop();
        });
    }

    fn fill(&self, views: &Views) {
        let startup = startup::is_on();
        let s = self.saved.settings().borrow();
        let (grounds, ground) = grounds(s.ground);
        views.each(|l| {
            l.set_shape(i32::from(s.shape == Shape::Disc));
            l.set_ticklet_size(s.size.into());
            l.set_snapped_look(s.snapped_look as i32);
            l.set_theme(s.theme as i32);
            l.set_ground_body(self.stage.ground());
            l.set_grounds(grounds.clone());
            l.set_ground(ground);
            l.set_startup(startup);
            l.set_hide_in_captures(s.privacy.hide_in_captures);
            l.set_hide_names(s.privacy.hide_names);
            l.set_ticklet(s.ticklet);
            l.set_seat(s.seat_in_settings.map_or(-1, i32::from));
        });
    }
}
