//! The sound of the alert and how long it lasts.

use super::{Page, Place};
use crate::{
    parts::{message::Speaker, saved::Saved, sounds::Sounds, views::Views},
    signal::Me,
    timing::Timing,
    Live,
};
use countlet_core::settings::{MAX_ALERT_SECS, OWN_SOUND};
use std::rc::Rc;

pub struct SoundPage {
    me: Me<SoundPage>,
    saved: Rc<Saved>,
    sounds: Rc<Sounds>,
    timing: Rc<Timing>,
    views: Rc<Views>,
    speaker: Rc<dyn Speaker>,
}

impl SoundPage {
    pub fn new(
        saved: Rc<Saved>,
        sounds: Rc<Sounds>,
        timing: Rc<Timing>,
        views: Rc<Views>,
        speaker: Rc<dyn Speaker>,
    ) -> Rc<Self> {
        let page = Rc::new_cyclic(|me| SoundPage { me: Me::new(me), saved, sounds, timing, views, speaker });
        page.sounds.preview_change.connect(page.me.link(|p, ()| {
            let on = p.sounds.is_previewing();
            p.views.each(|l| l.set_previewing(on));
        }));
        page
    }

    fn list(&self) {
        let own = self.saved.settings().borrow().own_sound.clone();
        self.sounds.list(own);
    }

    fn choose_own(&self) {
        let Some(owner) = self.views.settings_in_view().filter(|_| !self.sounds.is_choosing()) else { return };
        // The copy may be playing, and could not be replaced then.
        self.sounds.silence();
        self.sounds.choose_own(owner);
    }

    /// The name of the file the user chose, nothing if they cancelled, or why it cannot be used.
    pub fn take_own(&self, result: Result<Option<String>, &'static str>) {
        self.sounds.chosen();
        match result {
            Ok(None) => {}
            Ok(Some(name)) => {
                {
                    let mut s = self.saved.settings().borrow_mut();
                    s.own_sound = Some(name);
                    s.alert_sound = Some(OWN_SOUND.into());
                }
                self.list();
                self.views.each(|l| l.set_sounds(self.sounds.names()));
                self.saved.changed();
            }
            Err(why) => self.speaker.say(why),
        }
    }

    /// Plays the chosen sound as long as the alert would, or stops it.
    fn preview(&self) {
        if self.sounds.is_previewing() {
            return self.sounds.silence();
        }
        if let Some(file) = &self.saved.settings().borrow().alert_sound {
            self.sounds.preview(file, self.timing.alert_length(), self.me.call(|p| p.sounds.end_preview()));
        }
    }
}

impl Page for SoundPage {
    fn connect(&self, l: &Live<'_>) {
        self.list();
        l.set_sounds(self.sounds.names());
        l.on_choose_sound(self.me.link(|p, i: i32| {
            p.sounds.end_preview();
            p.saved.set(|s| s.alert_sound = p.sounds.file_at(i));
        }));
        l.on_preview_sound(self.me.call(SoundPage::preview));
        l.on_own_sound(self.me.call(SoundPage::choose_own));
        l.on_set_alert(self.me.link(|p, n: i32| p.timing.set_alert(n.clamp(1, MAX_ALERT_SECS.into()) as u8)));
    }

    fn fill(&self, views: &Views) {
        let s = self.saved.settings().borrow();
        let sound = self.sounds.place_of(s.alert_sound.as_deref());
        views.each(|l| {
            l.set_sound(sound);
            l.set_alert_secs(s.alert_secs.into());
        });
    }

    fn leave(&self, _: Place) {
        self.sounds.end_preview();
    }
}
