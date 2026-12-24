//! Apps and websites that the user names themselves, for the lists from which limits, rules and targets are chosen.

use super::Page;
use crate::{
    parts::{message::Speaker, views::Views},
    signal::Me,
    tracking::Tracking,
    usage::store::KnownApp,
    win::{choose, link},
    Live,
};
use countlet_core::browser::{host, typed_address};
use slint::SharedString;
use std::{cell::Cell, rc::Rc};

pub struct Picking {
    me: Me<Picking>,
    tracking: Rc<Tracking>,
    views: Rc<Views>,
    speaker: Rc<dyn Speaker>,
    /// Tells the open list that something was found, even if it is the same as before.
    turn: Cell<i32>,
}

const NO_SITE: &str = "Enter a website, such as youtube.com or youtube.com/shorts";

/// A website, or a part of it, as browsers write it.
pub fn address(text: &str) -> Option<String> {
    let typed = typed_address(text)?;
    let site = host(&typed);
    // Letters that browsers write in another way.
    let plain = typed_address(&link::plain_name(site)?)?;
    Some(plain + &typed[site.len()..])
}

impl Picking {
    pub fn new(tracking: Rc<Tracking>, views: Rc<Views>, speaker: Rc<dyn Speaker>) -> Rc<Self> {
        Rc::new_cyclic(|me| Picking { me: Me::new(me), tracking, views, speaker, turn: Cell::new(0) })
    }

    fn browse(&self) {
        if let Some(owner) = self.views.settings_in_view() {
            choose::app(owner);
        }
    }

    /// The user has shown an app, or something else.
    pub fn take_app(&self, chosen: Result<KnownApp, &'static str>) {
        match chosen {
            Ok(app) => self.found(0, self.tracking.known.add_app(app)),
            Err(why) => self.speaker.say(why),
        }
    }

    fn found(&self, kind: i32, place: usize) {
        self.views.fill();
        self.turn.set(self.turn.get().wrapping_add(1));
        self.views.each(|l| {
            l.set_found_kind(kind);
            l.set_found(place as i32);
            l.set_found_turn(self.turn.get());
        });
    }

    /// Why this is no website, or nothing once it is in the list.
    fn name_site(&self, text: &str) -> SharedString {
        let Some(site) = address(text) else { return NO_SITE.into() };
        self.found(1, self.tracking.known.add_site(site));
        SharedString::new()
    }
}

impl Page for Picking {
    fn connect(&self, l: &Live<'_>) {
        l.on_browse_app(self.me.call(Picking::browse));
        let me = self.me.weak();
        l.on_name_site(move |text| me.upgrade().map_or(SharedString::new(), |p| p.name_site(&text)));
    }

    fn fill(&self, _: &Views) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_as_browsers_write_them() {
        for (text, want) in [
            ("https://www.YouTube.com/Shorts/abc?x=1", Some("youtube.com/shorts/abc")),
            ("münchen.de/rad", Some("xn--mnchen-3ya.de/rad")),
            ("youtube.com", Some("youtube.com")),
            ("youtube", None),
            ("", None),
        ] {
            assert_eq!(address(text).as_deref(), want, "{text}");
        }
    }
}
