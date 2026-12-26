//! The page for reminders and limits.

use super::{
    boxes, typed_secs,
    rules::{both, rules_text, RulesPage},
    strings, Page, Place,
};
use crate::{
    lists::{at, put_all},
    parts::{message::Speaker, saved::Saved, views::Views},
    signal::Me,
    tracking::Tracking,
    usage::{Ask, Report},
    win::{clock, toast},
    LimitRow, Live,
};
use countlet_core::{
    browser::{called, PRIVATE_KEY},
    report::length,
    settings::{HealthSettings, Limit},
    status::short_length,
};
use slint::{SharedString, VecModel};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

/// Minutes that can be chosen.
const LIMITS: [u16; 11] = [15, 30, 45, 60, 90, 120, 180, 240, 300, 360, 480];

pub struct CarePage {
    me: Me<CarePage>,
    saved: Rc<Saved>,
    tracking: Rc<Tracking>,
    rules: Rc<RulesPage>,
    views: Rc<Views>,
    speaker: Rc<dyn Speaker>,
    /// The interval of the regular reminder as it is being typed.
    typed: Cell<Option<(i32, i32, i32)>>,
    /// The hours and minutes of the break reminder, the same way.
    typed_break: Cell<Option<(i32, i32)>>,
    /// The minutes and seconds before a break that starts by itself.
    typed_notice: Cell<Option<(i32, i32)>>,
    typed_warn: Cell<Option<(i32, i32)>>,
    /// Today's milliseconds for each limit.
    spent: RefCell<Vec<i64>>,
    rows: Rc<VecModel<LimitRow>>,
    /// The notes of CountLet are turned off in Windows.
    blocked: Cell<bool>,
}

fn minutes_text(mins: u16) -> String {
    short_length(u32::from(mins) * 60)
}

/// The closest entry, because the file can hold any number.
fn closest(all: &[u16], mins: u16) -> i32 {
    all.iter().enumerate().min_by_key(|(_, m)| m.abs_diff(mins)).map_or(-1, |(i, _)| i as i32)
}

fn limit_row(l: &Limit, spent: i64, now: i64) -> LimitRow {
    let free = l.is_free(now);
    let used = match spent {
        _ if free => "Unlimited until midnight".into(),
        ..60_000 => "Not used today".into(),
        _ => format!("{} used today", length(spent)),
    };
    let part = (spent as f64 / (f64::from(l.mins) * 60_000.0)).clamp(0.0, 1.0) as f32;
    LimitRow { name: l.title.as_str().into(), used: used.into(), part, choice: closest(&LIMITS, l.mins), pause: l.pause, free }
}

fn is_for_private(l: &Limit) -> bool {
    l.site && l.name == PRIVATE_KEY
}

/// What the lists on this page offer.
pub fn set_choices(l: &Live<'_>) {
    let all = LIMITS.map(|m| format!("{} a day", minutes_text(m)));
    l.set_limit_choices(strings(all.clone()));
    l.set_private_limits(strings(["None".to_owned()].into_iter().chain(all)));
}

impl CarePage {
    pub fn new(
        saved: Rc<Saved>,
        tracking: Rc<Tracking>,
        rules: Rc<RulesPage>,
        views: Rc<Views>,
        speaker: Rc<dyn Speaker>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|me| CarePage {
            me: Me::new(me),
            saved,
            tracking,
            rules,
            views,
            speaker,
            typed: Cell::new(None),
            typed_break: Cell::new(None),
            typed_notice: Cell::new(None),
            typed_warn: Cell::new(None),
            spent: RefCell::default(),
            rows: Rc::default(),
            blocked: Cell::new(false),
        })
    }

    fn turn(&self, on: bool) {
        self.tracking.change_care(|h| h.on = on);
        if on {
            self.look();
        }
    }

    fn look(&self) {
        let limits = self.saved.settings().borrow().health.limits.clone();
        self.blocked.set(toast::is_blocked());
        self.tracking.ask(Ask::Spent(limits));
    }

    /// The boxes were left, or their window closes.
    fn end_regular(&self) {
        let Some(typed) = self.typed.take() else { return };
        let range = HealthSettings::REGULAR;
        let secs = typed_secs(typed).clamp(*range.start(), *range.end());
        self.tracking.change_care(|h| h.regular_secs = secs);
    }

    fn end_break(&self) {
        let Some((h, m)) = self.typed_break.take() else { return };
        let range = HealthSettings::BREAK;
        let mins = (typed_secs((h, m, 0)) / 60).clamp((*range.start()).into(), (*range.end()).into());
        self.tracking.change_care(|h| h.break_mins = mins as u16);
    }

    fn end_notice(&self) {
        if let Some(typed) = self.typed_notice.take() {
            self.tracking.change_care(|h| h.rest_notice_secs = countdown_secs(typed));
        }
    }

    fn end_warn(&self) {
        if let Some(typed) = self.typed_warn.take() {
            self.tracking.change_care(|h| h.limit_warn_secs = countdown_secs(typed));
        }
    }

    fn save_rules(&self, which: i32, apps: &str, sites: &str) {
        let [rules, sites] = both(apps, sites);
        if !rules.faults().is_empty() || !sites.faults().is_empty() {
            return;
        }
        self.rules.close_editor();
        self.tracking.change_care(|h| match which {
            1 => (h.regular_except, h.own_off_sites) = (rules, sites),
            _ => h.quiet_apps = rules,
        });
    }

    fn add_limit(&self, kind: i32, i: i32, choice: i32, pause: bool) {
        let found = self.tracking.known.at(kind, i);
        let (Some((site, name, title)), Some(mins)) = (found, at(&LIMITS, choice)) else { return };
        if self.saved.settings().borrow().health.limits.len() >= HealthSettings::MOST_LIMITS {
            return self.speaker.say("You have reached the maximum number of limits");
        }
        self.tracking.change_care(|h| h.set_limit(Limit { site, name, title, mins, pause, free_until: None }));
        self.look();
    }

    /// `i` is a place in the list that begins with "None".
    fn limit_private(&self, i: i32) {
        let mins = at(&LIMITS, i - 1);
        self.tracking.change_care(|h| match (h.limits.iter().position(is_for_private), mins) {
            (Some(row), Some(mins)) => h.limits[row].mins = mins,
            (Some(row), None) => {
                h.limits.remove(row);
            }
            (None, Some(mins)) => {
                let (name, title) = (PRIVATE_KEY.to_owned(), called(PRIVATE_KEY));
                h.set_limit(Limit { site: true, name, title, mins, ..Default::default() });
            }
            (None, None) => {}
        });
        self.look();
    }

    fn connect_limits(&self, l: &Live<'_>) {
        l.set_limits(self.rows.clone().into());
        let f = self.me.link(|p, (row, choice): (i32, i32)| {
            let (Ok(row), Some(mins)) = (usize::try_from(row), at(&LIMITS, choice)) else { return };
            p.tracking.change_care(|h| {
                if let Some(l) = h.limits.get_mut(row) {
                    l.mins = mins;
                }
            });
        });
        l.on_choose_private_limit(self.me.link(CarePage::limit_private));
        l.on_choose_limit(move |row, choice| f((row, choice)));
        let f = self.me.link(|p, (row, pause): (i32, bool)| {
            p.tracking.change_care(|h| {
                if let Some(l) = usize::try_from(row).ok().and_then(|i| h.limits.get_mut(i)) {
                    l.pause = pause;
                }
            });
        });
        l.on_set_limit_pause(move |row, pause| f((row, pause)));
        l.on_restore_limit(self.me.link(|p, row: i32| {
            let of = |i: usize| p.saved.settings().borrow().health.limits.get(i).map(|l| (l.site, l.name.clone()));
            if let Some((site, name)) = usize::try_from(row).ok().and_then(of) {
                p.tracking.set_free(site, &name, false);
            }
        }));
        l.on_remove_limit(self.me.link(|p, row: i32| {
            let row = usize::try_from(row).unwrap_or(usize::MAX);
            if row < p.spent.borrow().len() {
                p.spent.borrow_mut().remove(row);
            }
            p.tracking.change_care(|h| {
                if row < h.limits.len() {
                    h.limits.remove(row);
                }
            });
        }));
        let f = self.me.link(|p, (kind, i, choice, pause): (i32, i32, i32, bool)| p.add_limit(kind, i, choice, pause));
        l.on_add_limit(move |kind, i, choice, pause| f((kind, i, choice, pause)));
    }

    fn connect_rest(&self, l: &Live<'_>) {
        l.on_set_rest(self.me.link(|p, n: i32| {
            let range = HealthSettings::REST;
            p.tracking.change_care(|h| h.rest_mins = n.clamp((*range.start()).into(), (*range.end()).into()) as u8);
        }));
        l.on_set_rest_covers(self.me.link(|p, on| p.tracking.change_care(|h| h.rest_covers = on)));
        l.on_set_rest_alone(self.me.link(|p, on| p.tracking.change_care(|h| h.rest_alone = on)));
        let f = self.me.link(|p, typed| {
            p.typed_notice.set(Some(typed));
            p.views.fill();
        });
        l.on_type_notice(move |m, s| f((m, s)));
        l.on_end_notice(self.me.call(CarePage::end_notice));
        let f = self.me.link(|p, typed| {
            p.typed_warn.set(Some(typed));
            p.views.fill();
        });
        l.on_type_warn(move |m, s| f((m, s)));
        l.on_end_warn(self.me.call(CarePage::end_warn));
    }
}

/// The typed length of a countdown.
fn countdown_secs((m, s): (i32, i32)) -> u16 {
    let range = HealthSettings::NOTICE;
    typed_secs((0, m, s)).clamp((*range.start()).into(), (*range.end()).into()) as u16
}

impl Page for CarePage {
    fn connect(&self, l: &Live<'_>) {
        set_choices(l);
        self.connect_limits(l);
        self.connect_rest(l);
        let f = self.me.link(|p, (which, apps, sites): (i32, SharedString, SharedString)| p.save_rules(which, &apps, &sites));
        l.on_save_care_rules(move |which, apps, sites| f((which, apps, sites)));
        l.on_look_at_care(self.me.call(CarePage::look));
        l.on_set_care(self.me.link(CarePage::turn));
        l.on_set_break(self.me.link(|p, on| p.tracking.change_care(|h| h.break_on = on)));
        let f = self.me.link(|p, typed| {
            p.typed_break.set(Some(typed));
            p.views.fill();
        });
        l.on_type_break(move |h, m| f((h, m)));
        l.on_end_break(self.me.call(CarePage::end_break));
        l.on_set_regular(self.me.link(|p, on| p.tracking.change_care(|h| h.regular_on = on)));
        let f = self.me.link(|p, typed| {
            p.typed.set(Some(typed));
            p.views.fill();
        });
        l.on_type_regular(move |h, m, s| f((h, m, s)));
        l.on_end_regular(self.me.call(CarePage::end_regular));
    }

    fn fill(&self, views: &Views) {
        let s = self.saved.settings().borrow();
        let (h, now) = (&s.health, clock::utc());
        let state = match h.on {
            false => "Off",
            true if s.is_frozen(now) => "On, but CountLet is frozen",
            true if self.blocked.get() => "Notifications for CountLet are turned off in Windows",
            true => "On. Uses your usage data on this computer",
        };
        let (hr, min, sec) = self.typed.get().unwrap_or(boxes(h.regular_secs));
        let (long, _, _) = boxes(u32::from(h.break_mins) * 60);
        let (break_hr, break_min) = self.typed_break.get().unwrap_or((long, i32::from(h.break_mins % 60)));
        let shown = |typed: &Cell<Option<(i32, i32)>>, secs: u16| {
            let (_, m, s) = boxes(secs.into());
            typed.get().unwrap_or((m, s))
        };
        let (notice_min, notice_sec) = shown(&self.typed_notice, h.rest_notice_secs);
        let (warn_min, warn_sec) = shown(&self.typed_warn, h.limit_warn_secs);
        let spent = self.spent.borrow();
        let of = |i: usize| spent.get(i).copied().unwrap_or(0);
        put_all(&self.rows, h.limits.iter().enumerate().map(|(i, l)| limit_row(l, of(i), now)).collect());
        let except = match (h.regular_except.count(), h.own_off_sites.count()) {
            (_, 0) => rules_text(&h.regular_except),
            (0, _) => rules_text(&h.own_off_sites),
            (apps, sites) => format!("{} rules", apps + sites),
        };
        let private = h.limits.iter().find(|l| is_for_private(l)).map_or(0, |l| closest(&LIMITS, l.mins) + 1);
        views.each(|l| {
            l.set_private_limit(private);
            l.set_care_on(h.on);
            l.set_care_state(state.into());
            l.set_break_on(h.break_on);
            l.set_break_hours(break_hr);
            l.set_break_minutes(break_min);
            l.set_regular_on(h.regular_on);
            l.set_regular_hours(hr);
            l.set_regular_minutes(min);
            l.set_regular_seconds(sec);
            l.set_regular_rules(h.regular_except.text().into());
            l.set_regular_site_rules(h.own_off_sites.text().into());
            l.set_regular_text(except.as_str().into());
            l.set_rest_minutes(h.rest_mins.into());
            l.set_rest_covers(h.rest_covers);
            l.set_rest_alone(h.rest_alone);
            l.set_notice_minutes(notice_min);
            l.set_notice_seconds(notice_sec);
            l.set_warn_minutes(warn_min);
            l.set_warn_seconds(warn_sec);
        });
    }

    fn news(&self, r: &Report) {
        if let Report::Spent(all) = r {
            self.spent.replace(all.clone());
        }
    }

    fn leave(&self, _: Place) {
        self.end_regular();
        self.end_break();
        self.end_notice();
        self.end_warn();
    }
}

#[cfg(test)]
mod tests {
    use super::{super::HOUR, *};

    #[test]
    fn a_limit_in_the_list() {
        let l = Limit { site: false, name: "a.exe".into(), title: "A".into(), mins: 120, ..Default::default() };
        let r = limit_row(&l, 72 * 60_000, 0);
        assert_eq!((r.used.as_str(), r.choice), ("1 h 12 min used today", 5));
        assert!((r.part - 0.6).abs() < 0.001);
        assert_eq!((limit_row(&l, 0, 0).used.as_str(), limit_row(&l, 9 * HOUR, 0).part), ("Not used today", 1.0));
        let free = limit_row(&Limit { free_until: Some(HOUR), ..l }, 9 * HOUR, 0);
        assert_eq!((free.used.as_str(), free.free), ("Unlimited until midnight", true));
    }
}
