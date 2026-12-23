//! The pages for reminders and sleep, and everything that the reminders show.

use crate::{
    app::App,
    dialogs::at,
    rings::{put_all, time_at},
    usage::{nights::date_number, Ask, Report},
    usage_page::{rules_text, Question},
    win::{clock, toast, window},
    LimitRow, Live, NightPart, NightRow, ReportMark, SpentWindow,
};
use countlet_core::{
    care::{in_words, minute_text, Notice, Reply},
    geometry::Rect,
    nights::{NightReport, Schedule, Summary},
    report::length,
    rules::{Kind, Rules},
    settings::{HealthSettings, Limit},
    status::{paused_text, short_length},
};
use slint::{winit_030::WinitWindowAccessor, ComponentHandle, ModelRc, PhysicalPosition, SharedString, Timer, TimerMode, VecModel};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ffi::c_void,
    rc::Rc,
    time::Duration,
};
use windows::Win32::Foundation::HWND;

const HOUR: i64 = 3_600_000;
const QUARTER: i64 = 15 * 60_000;
const QUARTERS: u16 = 96;
/// Minutes that can be chosen.
const BREAKS: [u16; 7] = [20, 30, 40, 50, 60, 90, 120];
const LIMITS: [u16; 11] = [15, 30, 45, 60, 90, 120, 180, 240, 300, 360, 480];
/// The pill opens, stays and leaves. The leaving matches `spent.slint`.
const PILL_TIME: Duration = Duration::from_millis(3400);
const PILL_LEAVES: Duration = Duration::from_millis(360);
/// Size of its window, as in `spent.slint`.
const PILL: (f32, f32) = (420.0, 52.0);
/// Below the title bar of the app, which often holds the widget.
const BELOW_TITLE: f32 = 52.0;
const IN_FULL: f32 = 20.0;
const NOTICE_TIME: Duration = Duration::from_secs(20);
/// While another card is open.
const NEXT_CARD: Duration = Duration::from_secs(10);

type Answered = Rc<dyn Fn(&App, bool)>;

#[derive(Default)]
pub struct CarePage {
    /// The interval of the regular reminder as it is being typed.
    typed: Cell<Option<(i32, i32, i32)>>,
    /// Today's milliseconds for each limit.
    spent: RefCell<Vec<i64>>,
    nights: RefCell<Vec<NightReport>>,
    limit_rows: Rc<VecModel<LimitRow>>,
    night_rows: Rc<VecModel<NightRow>>,
    /// The notes of Countlet are turned off in Windows.
    blocked: Cell<bool>,
    pill: RefCell<Option<SpentWindow>>,
    pill_end: Timer,
    /// What to do when a note in the notification centre is answered.
    said: RefCell<HashMap<&'static str, Answered>>,
    later: Timer,
}

fn strings(all: impl IntoIterator<Item = String>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(all.into_iter().map(Into::into).collect::<Vec<SharedString>>()))
}

fn minutes_text(mins: u16) -> String {
    short_length(u32::from(mins) * 60)
}

/// The closest entry, because the file can hold any number.
fn closest(all: &[u16], mins: u16) -> i32 {
    all.iter().enumerate().min_by_key(|(_, m)| m.abs_diff(mins)).map_or(-1, |(i, _)| i as i32)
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
    let span = format!("{} to {}", time_at(a), time_at(b));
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

/// What the lists on the two pages offer.
pub fn set_choices(l: &Live<'_>) {
    l.set_break_choices(strings(BREAKS.map(minutes_text)));
    l.set_limit_choices(strings(LIMITS.map(|m| format!("{} a day", minutes_text(m)))));
    l.set_clock_choices(strings((0..QUARTERS).map(|q| minute_text(q * 15))));
}

/// Where the pill belongs: in the middle near the top of the app.
fn pill_spot(app: Rect, area: Rect, size: (i32, i32), below: i32, margin: i32) -> (i32, i32) {
    let below = if app.h < size.1 + 2 * below { margin } else { below };
    let x = app.x + (app.w - size.0) / 2;
    let y = (app.y + below).min(area.y + area.h - size.1 - margin).max(area.y + margin);
    (x.min(area.x + area.w - size.0).max(area.x), y)
}

impl App {
    // ---- What is said ----

    /// Uses the notification centre of Windows if Countlet is installed, or else its own card.
    /// `then` gets true for the last text, the main button.
    pub fn say(&self, tag: &'static str, texts: [&str; 4], time: Duration, then: impl Fn(&App, bool) + 'static) {
        let then: Answered = Rc::new(then);
        let [title, text, first, main] = texts;
        let note = toast::Note { tag, title, text, buttons: [first, main], silent: false };
        if toast::is_ready() && toast::show(&note).is_ok() {
            self.dialogs.care.said.borrow_mut().insert(tag, then);
            return;
        }
        self.show_card(texts, time, move |a, yes| then(a, yes));
    }

    pub fn noted(&self, a: toast::Answer) {
        let Some((tag, then)) = self.dialogs.care.said.borrow_mut().remove_entry(a.tag.as_str()) else { return };
        // A click on the note itself opens what it is about, if there is something.
        match a.chosen {
            0 => then(self, false),
            1 => then(self, true),
            _ if ["crash", "failure"].contains(&tag) => then(self, true),
            _ => {}
        }
    }

    pub fn reply(&self, a: Reply) {
        self.usage().borrow().reply(a);
    }

    fn notice(&self, n: Notice) {
        if !toast::is_ready() && self.is_card_open() {
            let f = self.link(move |a, ()| a.notice(n.clone()));
            self.dialogs.care.later.start(TimerMode::SingleShot, NEXT_CARD, move || f(()));
            return;
        }
        let [title, text] = n.texts(clock::secs_of_day());
        let say = |tag, first: &str, main: &str, then: Answered| {
            self.say(tag, [&title, &text, first, main], NOTICE_TIME, move |a, yes| then(a, yes));
        };
        match n {
            Notice::Limit { site, name, .. } => say(
                "limit",
                "Unlimited for today",
                "15 more minutes",
                Rc::new(move |a, more| {
                    if more {
                        a.reply(Reply::More { site, name: name.clone() });
                    } else {
                        a.set_free(site, &name, true);
                    }
                }),
            ),
            Notice::Break { .. } => say(
                "break",
                "In 10 minutes",
                "Start break",
                Rc::new(|a, start| if start { a.start_break() } else { a.reply(Reply::BreakLater) }),
            ),
            Notice::Bedtime { .. } => say(
                "bedtime",
                "Not tonight",
                "OK",
                Rc::new(|a, ok| {
                    if !ok {
                        a.reply(Reply::NotTonight);
                    }
                }),
            ),
            Notice::BedtimeSoon { .. } => say("bedtime", "", "OK", Rc::new(|_, _| {})),
        }
    }

    // ---- The pill of the regular reminder ----

    fn show_pill(&self, secs: i64, app: HWND) {
        let Some(frame) = window::frame(app).filter(|_| window::is_open(app)) else { return };
        let middle = (frame.x + frame.w / 2, frame.y + frame.h / 2);
        let Some(screen) = window::screen_at(middle) else { return };
        let scale = window::scale_at(middle);
        let px = |v: f32| (v * scale).round() as i32;
        let whole = frame.w >= screen.all.w && frame.h >= screen.all.h;
        let area = if whole { screen.all } else { screen.work };
        let below = px(if whole { IN_FULL } else { BELOW_TITLE });
        let spot = pill_spot(frame, area, (px(PILL.0), px(PILL.1)), below, px(8.0));
        let care = &self.dialogs.care;
        let f = self.link(|a, ()| a.close_pill());
        care.pill_end.start(TimerMode::SingleShot, PILL_TIME, move || f(()));
        let text: SharedString = in_words(secs).into();
        if let Some(p) = care.pill.borrow().as_ref() {
            p.set_dark(self.is_dark());
            p.set_time(text);
            p.set_shown(true);
            if let Some(h) = window::handle(p.window()) {
                window::move_to(h, spot.0, spot.1);
            }
            return;
        }
        let Ok(p) = window::quietly(SpentWindow::new) else { return };
        p.set_time(text);
        p.set_dark(self.is_dark());
        p.set_still(!window::animations());
        p.window().set_position(PhysicalPosition::new(spot.0, spot.1));
        if p.show().is_err() {
            return;
        }
        let weak = p.as_weak();
        let _ = slint::spawn_local(async move {
            let Some(p) = weak.upgrade() else { return };
            if p.window().winit_window().await.is_ok() {
                if let Some(h) = window::handle(p.window()) {
                    // Clicks reach the app below.
                    window::make_floating(h, true);
                    window::move_to(h, spot.0, spot.1);
                }
                p.set_shown(true);
            }
        });
        care.pill.replace(Some(p));
    }

    fn close_pill(&self) {
        let care = &self.dialogs.care;
        let Some(p) = care.pill.borrow().as_ref().map(|p| p.as_weak()) else { return };
        if let Some(p) = p.upgrade() {
            p.set_shown(false);
        }
        let f = self.link(|a, ()| {
            if let Some(p) = a.dialogs.care.pill.take() {
                let _ = p.hide();
            }
        });
        care.pill_end.start(TimerMode::SingleShot, PILL_LEAVES, move || f(()));
    }

    pub fn care_news(&self, r: Report) {
        let care = &self.dialogs.care;
        match r {
            Report::Pill { secs, window } => return self.show_pill(secs, HWND(window as *mut c_void)),
            Report::PillOver => return self.close_pill(),
            Report::Notice(n) => return self.notice(n),
            Report::Cover(c) => return self.show_cover(c),
            Report::Spent(all) => drop(care.spent.replace(all)),
            Report::Nights(all) => drop(care.nights.replace(all)),
            // The schedule may have been turned on again meanwhile.
            Report::HasNights(true) if !self.settings().borrow().health.sleep.on && self.settings_in_view().is_some() => {
                self.ask_question(Question::Nights);
            }
            _ => {}
        }
        self.fill();
    }

    // ---- The pages ----

    pub fn change_care(&self, change: impl FnOnce(&mut HealthSettings)) {
        change(&mut self.settings().borrow_mut().health);
        let h = self.settings().borrow().health.clone();
        self.usage().borrow().care(&h);
        self.changed();
    }

    /// Turns the reminders or the sleep schedule on. Both need usage tracking.
    pub fn start_care(&self, sleep: bool) {
        if !self.settings().borrow().usage.on {
            return self.ask_question(Question::Track { sleep });
        }
        self.change_care(|h| if sleep { h.sleep.on = true } else { h.on = true });
        if sleep {
            self.look_at_nights();
        } else {
            self.look_at_care();
        }
    }

    fn set_sleep(&self, on: bool) {
        if on {
            return self.start_care(true);
        }
        self.change_care(|h| h.sleep.on = false);
        self.ask_usage(Ask::HasNights);
    }

    fn look_at_care(&self) {
        let now = clock::utc();
        if self.settings().borrow().health.paused_until.is_some_and(|t| t <= now) {
            self.change_care(|h| h.paused_until = None);
        }
        let limits = self.settings().borrow().health.limits.clone();
        self.dialogs.care.blocked.set(toast::is_blocked());
        self.ask_usage(Ask::Spent(limits));
    }

    fn plan(&self) -> Schedule {
        self.settings().borrow().health.sleep.schedule()
    }

    fn look_at_nights(&self) {
        if self.settings().borrow().health.sleep.on {
            self.ask_usage(Ask::Nights(self.plan()));
        }
    }

    pub fn fill_care(&self) {
        let care = &self.dialogs.care;
        let s = self.settings().borrow();
        let (h, now) = (&s.health, clock::utc());
        let state = match h.on {
            false if s.usage.on => "Off",
            false => "Off. Usage tracking turns on with this",
            true if s.usage.is_paused(now) => "Paused together with usage tracking",
            true if care.blocked.get() => "Notifications for Countlet are turned off in Windows",
            true => "On. Uses your usage data on this computer",
        };
        let left = h.paused_until.map_or(0, |until| (until - now).max(0)) as u64;
        let paused = if left > 0 { paused_text(left / 1000, clock::secs_of_day()) } else { String::new() };
        let secs = h.regular_secs as i32;
        let (hr, min, sec) = care.typed.get().unwrap_or((secs / 3600, secs / 60 % 60, secs % 60));
        let spent = care.spent.borrow();
        let of = |i: usize| spent.get(i).copied().unwrap_or(0);
        put_all(&care.limit_rows, h.limits.iter().enumerate().map(|(i, l)| limit_row(l, of(i), now)).collect());
        let (quiet, except) = (rules_text(&h.quiet_apps), rules_text(&h.regular_except));
        let plan = h.sleep.schedule();
        let sleep = length(i64::from(plan.length()) * 60_000);
        let sleep = match (h.sleep.on, plan.length() < 7 * 60) {
            (false, _) => "Off. Countlet doesn't look at your nights".into(),
            (true, true) => format!("{sleep}. Most adults need 7 hours or more"),
            (true, false) => format!("{sleep} between bedtime and wake time"),
        };
        let nights = care.nights.borrow();
        self.each_live(|l| {
            l.set_care_on(h.on);
            l.set_care_state(state.into());
            l.set_break_on(h.break_on);
            l.set_break_choice(closest(&BREAKS, h.break_mins));
            l.set_regular_on(h.regular_on);
            l.set_regular_hours(hr);
            l.set_regular_minutes(min);
            l.set_regular_seconds(sec);
            l.set_regular_rules(h.regular_except.text().into());
            l.set_regular_text(except.as_str().into());
            l.set_care_paused(paused.as_str().into());
            l.set_care_full(h.quiet_in_full);
            l.set_care_calls(h.quiet_in_calls);
            l.set_quiet_rules(h.quiet_apps.text().into());
            l.set_quiet_text(quiet.as_str().into());
            l.set_sleep_on(h.sleep.on);
            l.set_sleep_text(sleep.as_str().into());
            l.set_bed(i32::from(h.sleep.bed / 15));
            l.set_wake(i32::from(h.sleep.wake / 15));
            l.set_sleep_notify(h.sleep.notify);
            l.set_sleep_before(h.sleep.before);
            draw_nights(l, &care.night_rows, &nights);
        });
    }

    /// The boxes were left, or their window closes.
    pub fn end_regular(&self) {
        let Some((h, m, s)) = self.dialogs.care.typed.take() else { return };
        let part = |n: i32, unit: u32| n.max(0) as u32 * unit;
        let range = HealthSettings::REGULAR;
        let secs = (part(h, 3600) + part(m, 60) + part(s, 1)).clamp(*range.start(), *range.end());
        self.change_care(|h| h.regular_secs = secs);
    }

    fn save_care_rules(&self, which: i32, text: &str) {
        let rules = Rules::new(Kind::Apps, text);
        if !rules.faults().is_empty() {
            return;
        }
        self.rules_were_saved();
        self.change_care(|h| match which {
            1 => h.regular_except = rules,
            _ => h.quiet_apps = rules,
        });
    }

    fn add_limit(&self, kind: i32, i: i32, choice: i32, pause: bool) {
        let page = &self.dialogs.usage;
        let i = usize::try_from(i).unwrap_or(usize::MAX);
        let found = if kind == 1 {
            page.known_sites.borrow().get(i).map(|s| (s.clone(), s.clone()))
        } else {
            page.known.borrow().get(i).map(|r| (r.app.exe.to_lowercase(), r.app.name.clone()))
        };
        let (Some((name, title)), Some(mins)) = (found, at(&LIMITS, choice)) else { return };
        if self.settings().borrow().health.limits.len() >= HealthSettings::MOST_LIMITS {
            return self.show_message("You have reached the maximum number of limits");
        }
        self.change_care(|h| h.set_limit(Limit { site: kind == 1, name, title, mins, pause, free_until: None }));
        self.look_at_care();
    }

    fn set_plan(&self, bed: Option<u16>, wake: Option<u16>) {
        let old = self.plan();
        let new = Schedule { bed: bed.unwrap_or(old.bed), wake: wake.unwrap_or(old.wake) };
        if new.bed == new.wake {
            self.show_message("Bedtime and wake time can't be the same");
            return self.fill();
        }
        self.change_care(|h| (h.sleep.bed, h.sleep.wake) = (new.bed, new.wake));
        self.look_at_nights();
    }

    fn correct_night(&self, i: i32, times: Option<(i32, i32)>) {
        let night = self.dialogs.care.nights.borrow().get(usize::try_from(i).unwrap_or(usize::MAX)).map(|n| n.night);
        let Some(night) = night else { return };
        let minute = |q: i32| q.clamp(0, i32::from(QUARTERS) - 1) as u16 * 15;
        let times = match times {
            None => None,
            Some((from, to)) => match night.at(minute(from), minute(to)) {
                None => return self.show_message("A night can be up to 16 hours long"),
                some => some,
            },
        };
        self.ask_usage(Ask::CorrectNight(date_number(night.day), times, self.plan()));
    }

    pub fn connect_care(&self, l: &Live<'_>) {
        set_choices(l);
        l.set_limits(self.dialogs.care.limit_rows.clone().into());
        let f = self.link(|a, ()| a.look_at_care());
        l.on_look_at_care(move || f(()));
        l.on_set_care(self.link(|a, on| if on { a.start_care(false) } else { a.change_care(|h| h.on = false) }));
        l.on_set_break(self.link(|a, on| a.change_care(|h| h.break_on = on)));
        l.on_choose_break(self.link(|a, i| {
            if let Some(mins) = at(&BREAKS, i) {
                a.change_care(|h| h.break_mins = mins);
            }
        }));
        l.on_set_regular(self.link(|a, on| a.change_care(|h| h.regular_on = on)));
        let f = self.link(|a, typed| {
            a.dialogs.care.typed.set(Some(typed));
            a.fill();
        });
        l.on_type_regular(move |h, m, s| f((h, m, s)));
        let f = self.link(|a, ()| a.end_regular());
        l.on_end_regular(move || f(()));
        let f = self.link(|a, (row, choice): (i32, i32)| {
            let (Ok(row), Some(mins)) = (usize::try_from(row), at(&LIMITS, choice)) else { return };
            a.change_care(|h| {
                if let Some(l) = h.limits.get_mut(row) {
                    l.mins = mins;
                }
            });
        });
        l.on_choose_limit(move |row, choice| f((row, choice)));
        let f = self.link(|a, (row, pause): (i32, bool)| {
            a.change_care(|h| {
                if let Some(l) = usize::try_from(row).ok().and_then(|i| h.limits.get_mut(i)) {
                    l.pause = pause;
                }
            });
        });
        l.on_set_limit_pause(move |row, pause| f((row, pause)));
        l.on_restore_limit(self.link(|a, row: i32| {
            let of = |i: usize| a.settings().borrow().health.limits.get(i).map(|l| (l.site, l.name.clone()));
            if let Some((site, name)) = usize::try_from(row).ok().and_then(of) {
                a.set_free(site, &name, false);
            }
        }));
        l.on_remove_limit(self.link(|a, row: i32| {
            let row = usize::try_from(row).unwrap_or(usize::MAX);
            if row < a.dialogs.care.spent.borrow().len() {
                a.dialogs.care.spent.borrow_mut().remove(row);
            }
            a.change_care(|h| {
                if row < h.limits.len() {
                    h.limits.remove(row);
                }
            });
        }));
        let f = self.link(|a, (kind, i, choice, pause): (i32, i32, i32, bool)| a.add_limit(kind, i, choice, pause));
        l.on_add_limit(move |kind, i, choice, pause| f((kind, i, choice, pause)));
        l.on_pause_care(self.link(|a, how| {
            let until = match how {
                1 => Some(clock::utc() + HOUR),
                2 => Some(clock::next_day()),
                _ => None,
            };
            a.change_care(|h| h.paused_until = until);
        }));
        l.on_set_care_full(self.link(|a, on| a.change_care(|h| h.quiet_in_full = on)));
        l.on_set_care_calls(self.link(|a, on| a.change_care(|h| h.quiet_in_calls = on)));
        let f = self.link(|a, (which, text): (i32, SharedString)| a.save_care_rules(which, &text));
        l.on_save_care_rules(move |which, text| f((which, text)));
        self.connect_sleep(l);
    }

    fn connect_sleep(&self, l: &Live<'_>) {
        let f = self.link(|a, ()| a.look_at_nights());
        l.on_look_at_nights(move || f(()));
        l.on_set_sleep(self.link(App::set_sleep));
        let minute = |q: i32| q.clamp(0, i32::from(QUARTERS) - 1) as u16 * 15;
        l.on_choose_bed(self.link(move |a, q| a.set_plan(Some(minute(q)), None)));
        l.on_choose_wake(self.link(move |a, q| a.set_plan(None, Some(minute(q)))));
        l.on_set_sleep_notify(self.link(|a, on| a.change_care(|h| h.sleep.notify = on)));
        l.on_set_sleep_before(self.link(|a, on| a.change_care(|h| h.sleep.before = on)));
        let f = self.link(|a, (i, from, to): (i32, i32, i32)| a.correct_night(i, Some((from, to))));
        l.on_correct_night(move |i, from, to| f((i, from, to)));
        l.on_use_estimate(self.link(|a, i| a.correct_night(i, None)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use countlet_core::nights::Night;

    #[test]
    fn the_pill_lies_in_the_middle_near_the_top() {
        let area = Rect::new(0, 0, 1920, 1032);
        let spot = |app| pill_spot(app, area, (420, 52), 52, 8);
        assert_eq!(spot(Rect::new(0, 0, 1920, 1032)), (750, 52));
        assert_eq!(spot(Rect::new(100, 200, 800, 600)), (290, 252));
        assert_eq!(spot(Rect::new(100, 200, 800, 120)), (290, 208), "a low window");
        // Partly outside the screen it still can be read.
        assert_eq!(spot(Rect::new(-700, -300, 800, 600)), (0, 8));
        assert_eq!(spot(Rect::new(1700, 1000, 800, 600)), (1500, 972));
    }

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
