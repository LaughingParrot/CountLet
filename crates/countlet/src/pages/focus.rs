//! The page for a time in which the user wants to stay with a few apps and websites.

use super::{
    boxes,
    care::needs_tracking,
    questions::Questions,
    strings, typed_secs, Page, Place,
};
use crate::{
    lists::put_all,
    parts::{message::Speaker, saved::Saved, views::Views},
    signal::Me,
    tracking::Tracking,
    usage::{Ask, Report},
    Live, NamedRow, PageName,
};
use countlet_core::{
    focus::{FocusList, FocusSettings, Going, Target},
    report::length,
    status::short_length,
};
use slint::{SharedString, VecModel};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

pub struct FocusPage {
    me: Me<FocusPage>,
    saved: Rc<Saved>,
    tracking: Rc<Tracking>,
    questions: Rc<Questions>,
    views: Rc<Views>,
    speaker: Rc<dyn Speaker>,
    /// Hours and minutes of the duration, and minutes and seconds away, as they are being typed.
    typed: Cell<Option<(i32, i32)>>,
    typed_away: Cell<Option<(i32, i32)>>,
    going: RefCell<Option<Going>>,
    rows: Rc<VecModel<NamedRow>>,
}

fn left(g: &Going) -> String {
    if g.left < 60_000 { "Under a minute left".into() } else { format!("{} left", length(g.left)) }
}

fn state(going: Option<&Going>, list: &FocusList) -> String {
    match going {
        Some(g) => {
            let with = if g.within < 60_000 { "just begun".into() } else { format!("{} with it so far", length(g.within)) };
            let away = if g.is_away { ". You are elsewhere now" } else { "" };
            format!("{}: {}, {with}{away}", g.name, left(g).to_lowercase())
        }
        None => format!("Off. {} for {}", list.name, short_length(u32::from(list.mins) * 60)),
    }
}

impl FocusPage {
    pub fn new(
        saved: Rc<Saved>,
        tracking: Rc<Tracking>,
        questions: Rc<Questions>,
        views: Rc<Views>,
        speaker: Rc<dyn Speaker>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|me| FocusPage {
            me: Me::new(me),
            saved,
            tracking,
            questions,
            views,
            speaker,
            typed: Cell::default(),
            typed_away: Cell::default(),
            going: RefCell::default(),
            rows: Rc::default(),
        })
    }

    fn turn(&self, on: bool) {
        if !on {
            return self.tracking.focus(None);
        }
        self.end_times();
        let list = self.saved.settings().borrow().focus.list().clone();
        if list.targets.is_empty() {
            self.views.open_page(PageName::Focus);
            return self.speaker.say("First add an app or website that you want to use");
        }
        if !self.tracking.is_running() {
            // The menu of the tray has closed, so the question needs another window.
            if !self.views.any_open() {
                self.views.open_page(PageName::Focus);
            }
            return self.questions.ask(needs_tracking("A target needs"), self.me.call(|p| {
                p.tracking.run();
                p.turn(true);
            }));
        }
        self.tracking.focus(Some(list));
    }

    /// While a focus runs, its list stays as it is.
    fn change(&self, f: impl FnOnce(&mut FocusSettings)) {
        if self.going.borrow().is_none() {
            self.saved.set(|s| f(&mut s.focus));
        }
    }

    /// The boxes were left, or something else happens to the list.
    fn end_times(&self) {
        let (typed, away) = (self.typed.take(), self.typed_away.take());
        if typed.is_none() && away.is_none() {
            return;
        }
        self.change(|f| {
            let l = f.list_mut();
            if let Some((h, m)) = typed {
                let (least, most) = (*FocusList::MINS.start(), *FocusList::MINS.end());
                l.mins = (typed_secs((h, m, 0)) / 60).clamp(least.into(), most.into()) as u16;
            }
            if let Some((m, s)) = away {
                l.away_secs = typed_secs((0, m, s)).clamp(*FocusList::AWAY.start(), *FocusList::AWAY.end());
            }
        });
        self.views.fill();
    }

    fn name(&self, text: &str) {
        let name: String = text.chars().take(FocusList::LONGEST_NAME).collect();
        if !name.trim().is_empty() {
            self.change(|f| f.list_mut().name = name);
        }
    }

    fn add_target(&self, kind: i32, i: i32) {
        let Some((site, name, title)) = self.tracking.known.at(kind, i) else { return };
        let full = self.saved.settings().borrow().focus.list().targets.len() >= FocusList::MOST_TARGETS;
        if full {
            return self.speaker.say("This target has no room for more");
        }
        self.change(|f| {
            f.list_mut().add(Target { site, name, title });
        });
    }
}

impl Page for FocusPage {
    fn connect(&self, l: &Live<'_>) {
        l.set_focus_targets(self.rows.clone().into());
        l.on_turn_focus(self.me.link(FocusPage::turn));
        l.on_look_at_focus(self.me.call(|p| p.tracking.ask(Ask::Focus)));
        l.on_choose_focus(self.me.link(|p, i: i32| {
            p.end_times();
            p.change(|f| f.chosen = usize::try_from(i).unwrap_or(0).min(f.lists.len() - 1));
        }));
        l.on_add_focus(self.me.call(|p| {
            p.end_times();
            if p.saved.settings().borrow().focus.lists.len() >= FocusSettings::MOST_LISTS {
                return p.speaker.say("You have reached the maximum number of saved targets");
            }
            p.change(|f| {
                f.add();
            });
        }));
        l.on_remove_focus(self.me.call(|p| {
            p.end_times();
            p.change(FocusSettings::remove);
        }));
        l.on_name_focus(self.me.link(|p, text: SharedString| p.name(&text)));
        let f = self.me.link(|p, typed| {
            p.typed.set(Some(typed));
            p.views.fill();
        });
        l.on_type_focus(move |h, m| f((h, m)));
        let f = self.me.link(|p, typed| {
            p.typed_away.set(Some(typed));
            p.views.fill();
        });
        l.on_type_focus_away(move |m, s| f((m, s)));
        l.on_end_focus_times(self.me.call(FocusPage::end_times));
        let f = self.me.link(|p, (kind, i)| p.add_target(kind, i));
        l.on_add_target(move |kind, i| f((kind, i)));
        l.on_remove_target(self.me.link(|p, i: i32| {
            p.change(|f| {
                let targets = &mut f.list_mut().targets;
                if usize::try_from(i).is_ok_and(|i| i < targets.len()) {
                    targets.remove(i as usize);
                }
            });
        }));
    }

    fn fill(&self, views: &Views) {
        let s = self.saved.settings().borrow();
        let (list, going) = (s.focus.list(), self.going.borrow());
        let kind = |t: &Target| if t.site { "Website" } else { "App" };
        put_all(&self.rows, list.targets.iter().map(|t| NamedRow { name: t.title.as_str().into(), note: kind(t).into() }).collect());
        let (hours, minutes, _) = boxes(u32::from(list.mins) * 60);
        let (hours, minutes) = self.typed.get().unwrap_or((hours, minutes));
        let away = (list.away_secs as i32 / 60, list.away_secs as i32 % 60);
        let (away_mins, away_secs) = self.typed_away.get().unwrap_or(away);
        let short = match going.as_ref() {
            Some(g) => left(g),
            None => format!("{}, {}", list.name, short_length(u32::from(list.mins) * 60)),
        };
        let names = strings(s.focus.lists.iter().map(|l| l.name.clone()));
        views.each(|l| {
            l.set_focus_on(going.is_some());
            l.set_focus_state(state(going.as_ref(), list).into());
            l.set_focus_short(short.as_str().into());
            l.set_focus_lists(names.clone());
            l.set_focus_list(s.focus.chosen as i32);
            l.set_focus_name(list.name.as_str().into());
            l.set_focus_hours(hours);
            l.set_focus_minutes(minutes);
            l.set_focus_away_minutes(away_mins);
            l.set_focus_away_seconds(away_secs);
        });
    }

    fn news(&self, r: &Report) {
        if let Report::Focus(g) = r {
            self.going.replace(g.clone());
        }
    }

    fn enter(&self, _: Place) {
        if self.going.borrow().is_some() {
            self.tracking.ask(Ask::Focus);
        }
    }

    fn leave(&self, _: Place) {
        self.end_times();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn how_it_is_going_in_words() {
        const MINUTE: i64 = 60_000;
        let list = FocusList { name: "Study".into(), mins: 90, ..Default::default() };
        assert_eq!(state(None, &list), "Off. Study for 1 h 30 min");
        let g = Going { name: "Study".into(), left: 42 * MINUTE, within: 0, is_away: false };
        assert_eq!(state(Some(&g), &list), "Study: 42 min left, just begun");
        let g = Going { left: 59_999, within: 88 * MINUTE, is_away: true, ..g };
        assert_eq!(state(Some(&g), &list), "Study: under a minute left, 1 h 28 min with it so far. You are elsewhere now");
    }
}
