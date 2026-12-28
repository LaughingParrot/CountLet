//! TickLet on the screen and in the settings window, the theme, and starting with Windows.

use super::Page;
use crate::{
    diag,
    parts::{message::Speaker, saved::Saved, views::Views},
    signal::Me,
    widget::{hand::Hand, ring::drawn, stage::Stage},
    win::{dialog, startup, window},
    GroundRow, Live,
};
use countlet_core::{
    health::Problem,
    settings::{Ground, Shape, SnappedLook, Theme},
};
use slint::{Color, ModelRc, VecModel};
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
        match usize::try_from(i).ok().and_then(|i| Ground::OFFERED.get(i)) {
            Some((_, dark, light)) => self.stage.choose_ground(Ground::Pair { dark: *dark, light: *light }),
            None => self.views.each(|l| l.set_mixing(true)),
        }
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

fn parts(c: Color) -> [u8; 3] {
    [c.red(), c.green(), c.blue()]
}

/// Such as `#12213F`, also without the sign.
fn colour_of(code: &str) -> Option<[u8; 3]> {
    let code = code.trim().trim_start_matches('#');
    let whole = code.len() == 6 && code.bytes().all(|b| b.is_ascii_hexdigit());
    let [_, r, g, b] = whole.then(|| u32::from_str_radix(code, 16).ok())??.to_be_bytes();
    Some([r, g, b])
}

/// The colours to choose from, and which of them it is. The last one is the user's own.
fn grounds(now: Ground) -> (ModelRc<GroundRow>, i32) {
    let row = |name: &str, (dark, light)| GroundRow { name: name.into(), dark: drawn(dark), light: drawn(light) };
    let mut rows: Vec<_> = Ground::OFFERED.iter().map(|(name, dark, light)| row(name, (*dark, *light))).collect();
    let own = if now.offered().is_none() { now.pair() } else { ([0x5a, 0x61, 0x70], [0xa9, 0xb1, 0xc0]) };
    rows.push(row("Your own colors", own));
    let at = now.offered().unwrap_or(rows.len() - 1);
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
        let f = self.me.link(|p, (dark, light)| p.stage.choose_ground(Ground::Pair { dark: parts(dark), light: parts(light) }));
        l.on_set_own_ground(move |dark, light| f((dark, light)));
        l.on_name_of_colour(|c| slint::format!("#{:02X}{:02X}{:02X}", c.red(), c.green(), c.blue()));
        l.on_is_colour(|code| colour_of(&code).is_some());
        l.on_colour_of(|code| drawn(colour_of(&code).unwrap_or_default()));
        l.on_choose_theme(self.me.link(|p, i: i32| {
            let theme = [Theme::System, Theme::Light, Theme::Dark][i.clamp(0, 2) as usize];
            p.saved.settings().borrow_mut().theme = theme;
            p.stage.show_look();
            p.saved.changed();
        }));
        l.on_turn_ticklet(self.me.link(|p, on| p.saved.set(|s| s.ticklet = on)));
        l.on_place_seat(self.me.link(|p, at: i32| p.stage.seat_face(u8::try_from(at).ok().filter(|n| *n <= 100))));
        l.on_take_out(self.me.call(|p| p.hand.take_out()));
        l.on_let_go(self.me.call(|p| p.hand.release()));
        l.on_face_placed(|x, y, w, h| dialog::keep_free([x, y, w, h]));
        l.on_menu_placed(|width, x, y, w, h| dialog::menu_placed(width, [x, y, w, h]));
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
            l.set_inside(self.stage.is_inside());
            l.set_seat(self.stage.face_seat().map_or(-1, i32::from));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_of_colours() {
        assert_eq!([" #12213f ", "12213F"].map(colour_of), [Some([0x12, 0x21, 0x3f]); 2]);
        for wrong in ["", "#", "#12213", "#12213ff", "#12213g", "+12213", "ééé"] {
            assert_eq!(colour_of(wrong), None, "{wrong}");
        }
    }
}
