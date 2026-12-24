//! The page for the sleep schedule and the last nights.

use super::{
    care::needs_tracking,
    questions::{Question, Questions},
    strings, Page, HOUR,
};
use crate::{
    gray::GrayScreen,
    lists::put_all,
    parts::{message::Speaker, saved::Saved, views::Views},
    signal::Me,
    tracking::Tracking,
    usage::{nights::date_number, Ask, Report},
    win::clock::{self, text_at},
    Live, NightPart, NightRow, ReportMark,
};
use countlet_core::{
    care::minute_text,
    nights::{NightReport, Schedule, Summary},
    report::length,
};
use slint::{ModelRc, VecModel};
use std::{cell::RefCell, rc::Rc};

const QUARTER: i64 = 15 * 60_000;
const QUARTERS: u16 = 96;

pub struct SleepPage {
    me: Me<SleepPage>,
    saved: Rc<Saved>,
    tracking: Rc<Tracking>,
    questions: Rc<Questions>,
    views: Rc<Views>,
    speaker: Rc<dyn Speaker>,
    gray: Rc<GrayScreen>,
    nights: RefCell<Vec<NightReport>>,
    rows: Rc<VecModel<NightRow>>,
}

/// The minute of the day for a place in the list of times.
fn minute_at(quarter: i32) -> u16 {
    quarter.clamp(0, i32::from(QUARTERS) - 1) as u16 * 15
}

/// The closest quarter of an hour on the clock.
fn quarter_of(ms: i64) -> i32 {
    let minute = clock::local(ms + QUARTER / 2).map_or(0, |t| i32::from(t.wHour) * 60 + i32::from(t.wMinute));
    minute / 15
}

fn weekday(day: i64) -> &'static str {
    let names = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    clock::local(day).and_then(|t| names.get(usize::from(t.wDayOfWeek))).copied().unwrap_or("this")
}

fn night_row(n: &NightReport) -> NightRow {
    let (from, to) = n.night.window();
    let place = |ms: i64| ((ms - from) as f64 / (to - from).max(1) as f64).clamp(0.0, 1.0) as f32;
    let part = |(a, b): (i64, i64)| NightPart { from: place(a), length: place(b) - place(a) };
    let sleep = n.sleep.map(part).unwrap_or_default();
    let (a, b) = n.sleep.unwrap_or((n.night.bed, n.night.wake));
    let span = format!("{} to {}", text_at(a), text_at(b));
    let name = weekday(n.night.day);
    NightRow {
        name: name[..3].into(),
        title: format!("{name} night").into(),
        text: n.sleep.map_or("Unknown".into(), |(a, b)| length(b - a)).into(),
        estimate: match (n.sleep, n.corrected) {
            (None, _) => "There was not enough use for an estimate".into(),
            (_, true) => format!("Corrected by you: {span}").into(),
            _ => format!("Estimated: {span}").into(),
        },
        known: n.sleep.is_some(),
        corrected: n.corrected,
        from: sleep.from,
        length: sleep.length,
        uses: ModelRc::new(VecModel::from(n.used.iter().copied().map(part).collect::<Vec<_>>())),
        from_choice: quarter_of(a),
        to_choice: quarter_of(b),
    }
}

/// Every second full hour of the clock below the chart.
fn night_marks(n: &NightReport) -> Vec<ReportMark> {
    let (from, to) = n.night.window();
    let hours = (n.night.day / HOUR..).map(|h| h * HOUR + n.night.day % HOUR);
    let inside = hours.skip_while(|t| *t < from).take_while(|t| *t <= to);
    let even = inside.filter(|t| clock::local(*t).is_some_and(|l| l.wHour % 2 == 0));
    let short = |t: i64| clock::local(t).map_or(String::new(), |l| {
        format!("{} {}", (l.wHour + 11) % 12 + 1, if l.wHour < 12 { "AM" } else { "PM" })
    });
    even.map(|t| ReportMark { from: ((t - from) as f64 / (to - from) as f64) as f32, text: short(t).into() }).collect()
}

/// Shows the nights on the sleep page.
pub fn draw_nights(l: &Live<'_>, rows: &Rc<VecModel<NightRow>>, all: &[NightReport]) {
    // Changing a row that is being corrected would do no harm, but nothing changes without a reason.
    put_all(rows, all.iter().map(night_row).collect());
    let s = Summary::new(all);
    let text = |ms: Option<i64>| ms.map_or("Unknown".into(), length);
    l.set_night_average(text(s.average).into());
    l.set_night_difference(text(s.difference).into());
    l.set_night_late(format!("{} night{}", s.late, if s.late == 1 { "" } else { "s" }).into());
    if let Some(n) = all.last() {
        l.set_night_marks(ModelRc::new(VecModel::from(night_marks(n))));
        let (from, to) = n.night.window();
        let part = |ms: i64| (ms as f64 / (to - from) as f64) as f32;
        l.set_plan_from(part(n.night.bed - from));
        l.set_plan_length(part(n.night.wake - n.night.bed));
    }
    l.set_nights(rows.clone().into());
}

/// What the lists on this page offer.
pub fn set_choices(l: &Live<'_>) {
    l.set_clock_choices(strings((0..QUARTERS).map(|q| minute_text(q * 15))));
}

impl SleepPage {
    pub fn new(
        saved: Rc<Saved>,
        tracking: Rc<Tracking>,
        questions: Rc<Questions>,
        views: Rc<Views>,
        speaker: Rc<dyn Speaker>,
        gray: Rc<GrayScreen>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|me| SleepPage {
            me: Me::new(me),
            saved,
            tracking,
            questions,
            views,
            speaker,
            gray,
            nights: RefCell::default(),
            rows: Rc::default(),
        })
    }

    fn turn(&self, on: bool) {
        if on && !self.tracking.is_on() {
            return self.questions.ask(needs_tracking("The sleep schedule needs"), self.me.call(|p| {
                p.tracking.change(|u| (u.on, u.paused_until) = (true, None));
                p.turn(true);
            }));
        }
        self.tracking.change_care(|h| h.sleep.on = on);
        if on {
            self.look();
        } else {
            self.tracking.ask(Ask::HasNights);
        }
    }

    fn is_on(&self) -> bool {
        self.saved.settings().borrow().health.sleep.on
    }

    fn plan(&self) -> Schedule {
        self.saved.settings().borrow().health.sleep.schedule()
    }

    fn look(&self) {
        if self.is_on() {
            self.tracking.ask(Ask::Nights(self.plan()));
        }
    }

    /// It was turned off. The user may have turned it on again meanwhile.
    fn offer_to_delete(&self) {
        if self.is_on() || self.views.settings_in_view().is_none() {
            return;
        }
        let detail = "CountLet no longer looks at your nights. You can also delete the times you entered.";
        let q = Question::new("Delete the nights you corrected?", detail, "Delete").or("Keep");
        self.questions.ask(q, self.me.call(|p| p.tracking.ask(Ask::ForgetNights)));
    }

    fn set_plan(&self, bed: Option<u16>, wake: Option<u16>) {
        let old = self.plan();
        let new = Schedule { bed: bed.unwrap_or(old.bed), wake: wake.unwrap_or(old.wake) };
        if new.bed == new.wake {
            self.speaker.say("Bedtime and wake time can't be the same");
            return self.views.fill();
        }
        self.tracking.change_care(|h| (h.sleep.bed, h.sleep.wake) = (new.bed, new.wake));
        self.look();
    }

    fn gray_done(&self, done: bool) {
        if !done {
            self.speaker.say("Windows can't do that while its own color filter is on");
        }
    }

    fn correct(&self, i: i32, times: Option<(i32, i32)>) {
        let night = self.nights.borrow().get(usize::try_from(i).unwrap_or(usize::MAX)).map(|n| n.night);
        let Some(night) = night else { return };
        let times = match times {
            None => None,
            Some((from, to)) => match night.at(minute_at(from), minute_at(to)) {
                None => return self.speaker.say("A night can be up to 16 hours long"),
                some => some,
            },
        };
        self.tracking.ask(Ask::CorrectNight(date_number(night.day), times, self.plan()));
    }
}

impl Page for SleepPage {
    fn connect(&self, l: &Live<'_>) {
        set_choices(l);
        l.on_look_at_nights(self.me.call(SleepPage::look));
        l.on_set_sleep(self.me.link(SleepPage::turn));
        l.on_choose_bed(self.me.link(|p, q| p.set_plan(Some(minute_at(q)), None)));
        l.on_choose_wake(self.me.link(|p, q| p.set_plan(None, Some(minute_at(q)))));
        l.on_set_sleep_notify(self.me.link(|p, on| p.tracking.change_care(|h| h.sleep.notify = on)));
        l.on_set_sleep_before(self.me.link(|p, on| p.tracking.change_care(|h| h.sleep.before = on)));
        let f = self.me.link(|p, (i, from, to): (i32, i32, i32)| p.correct(i, Some((from, to))));
        l.on_correct_night(move |i, from, to| f((i, from, to)));
        l.on_set_gray(self.me.link(|p, on| p.tracking.change_care(|h| h.sleep.gray = on)));
        l.on_set_gray_early(self.me.link(|p, on| p.tracking.change_care(|h| h.sleep.gray_early = on)));
        l.on_try_gray(self.me.call(|p| p.gray_done(p.gray.try_out())));
        l.on_turn_gray(self.me.link(|p, on| p.gray_done(p.gray.choose(on))));
        l.on_use_estimate(self.me.link(|p, i| p.correct(i, None)));
    }

    fn fill(&self, views: &Views) {
        let h = &self.saved.settings().borrow().health;
        let plan = h.sleep.schedule();
        let sleep = length(i64::from(plan.length()) * 60_000);
        let sleep = match (h.sleep.on, plan.length() < 7 * 60) {
            (false, _) => "Off. CountLet doesn't look at your nights".into(),
            (true, true) => format!("{sleep}. Most adults need 7 hours or more"),
            (true, false) => format!("{sleep} between bedtime and wake time"),
        };
        let nights = self.nights.borrow();
        views.each(|l| {
            l.set_sleep_on(h.sleep.on);
            l.set_sleep_text(sleep.as_str().into());
            l.set_bed(i32::from(h.sleep.bed / 15));
            l.set_wake(i32::from(h.sleep.wake / 15));
            l.set_sleep_notify(h.sleep.notify);
            l.set_sleep_before(h.sleep.before);
            l.set_gray(h.sleep.gray);
            l.set_gray_early(h.sleep.gray_early);
            l.set_gray_now(self.gray.is_on());
            draw_nights(l, &self.rows, &nights);
        });
    }

    fn news(&self, r: &Report) {
        match r {
            Report::Nights(all) => drop(self.nights.replace(all.clone())),
            Report::HasNights(true) => self.offer_to_delete(),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use countlet_core::nights::Night;

    #[test]
    fn a_night_in_the_chart() {
        let day = clock::midnight(2026, 12, 20).unwrap();
        let night = Night::new(day, clock::day_after(day), &Schedule { bed: 1410, wake: 420 });
        let sleep = Some((night.bed + HOUR, night.wake));
        let n = NightReport { night, sleep, used: vec![(night.bed, night.bed + HOUR)], corrected: false };
        let r = night_row(&n);
        assert_eq!((r.name.as_str(), r.title.as_str(), r.text.as_str()), ("Sun", "Sunday night", "6 h 30 min"));
        assert_eq!(r.estimate, "Estimated: 12:30 AM to 7:00 AM");
        assert_eq!((r.from_choice, r.to_choice), (2, 28));
        // 14.5 hours in all, from 20:30.
        assert!((r.from - 4.0 / 14.5).abs() < 0.001 && (r.length - 6.5 / 14.5).abs() < 0.001);
        let marks = night_marks(&n);
        assert_eq!((marks[0].text.as_str(), marks.len()), ("10 PM", 7));
        let none = night_row(&NightReport { sleep: None, ..n });
        assert_eq!((none.text.as_str(), none.known, none.from_choice), ("Unknown", false, 94));
    }
}
