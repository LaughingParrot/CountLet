//! How each alert appears and sounds.

use super::{boxes, strings, typed_secs, Page, Place};
use crate::{
    announcer::{Announcer, Telling},
    lists::{at, put_all},
    parts::{message::Speaker, saved::Saved, sounds::Sounds, views::Views},
    reminders, rest,
    signal::Me,
    tracking::Tracking,
    AlertRow, Live, Minutes,
};
use countlet_core::{
    alerts::{Alert, Alerts, Fitting, Look, Way},
    care::{spent_text, Notice},
    focus::FocusNotice,
    note::Brief,
    settings::{Settings, OWN_SOUND},
    spots::Place as PillPlace,
    tones::Tone,
};
use slint::VecModel;
use std::{cell::Cell, rc::Rc, time::Duration};

pub struct AlertsPage {
    me: Me<AlertsPage>,
    saved: Rc<Saved>,
    sounds: Rc<Sounds>,
    announcer: Rc<Announcer>,
    tracking: Rc<Tracking>,
    views: Rc<Views>,
    speaker: Rc<dyn Speaker>,
    rows: Rc<VecModel<AlertRow>>,
    /// The one that is being changed.
    open: Cell<Option<Alert>>,
    /// The one whose sound can be heard.
    tried: Cell<Option<Alert>>,
    /// How long messages wait, as it is being typed.
    typed: Cell<Option<(i32, i32)>>,
    /// The same for one of the times of the open alert.
    typed_time: Cell<Option<(i32, (i32, i32))>>,
}

/// So long a sound rings first if it is not to ring only once.
const RINGS: u16 = 10;

/// The times of an alert, in the order of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Time {
    Least,
    Most,
    Ring,
}

impl Time {
    const ALL: [Time; 3] = [Time::Least, Time::Most, Time::Ring];

    fn of(self, l: &Look) -> u16 {
        match self {
            Time::Least => l.least_secs,
            Time::Most => l.most_secs,
            Time::Ring => l.ring_secs,
        }
    }

    fn set(self, l: &mut Look, secs: u16) {
        match self {
            Time::Least => l.set_least(secs),
            Time::Most => l.set_most(secs),
            // Whoever wants it once says so in another way.
            Time::Ring => l.set_ring(secs.max(1)),
        }
    }
}

/// When it comes.
fn note(a: Alert, s: &Settings) -> String {
    let every = |secs: u32| countlet_core::status::short_length(secs);
    match a {
        Alert::TimeUp => "The timer has ended".into(),
        Alert::Interval => format!("Stopwatch, every {}", every(s.stopwatch_every_secs)),
        Alert::Break => format!("Every {} of use", every(u32::from(s.health.break_mins) * 60)),
        Alert::Spent => format!("Every {}", every(s.health.regular_secs)),
        Alert::Limit => "Apps and websites".into(),
        Alert::Focus => "While a target runs".into(),
        Alert::Bedtime if s.health.sleep.before => "And 30 minutes before".into(),
        Alert::Bedtime => "During your sleep time".into(),
        Alert::Failure => "A crash or a problem".into(),
        Alert::Browser => "The extension has stopped".into(),
        Alert::Update => "CountLet can be updated".into(),
    }
}

/// What must be turned on before this alert can come at all.
fn missing(a: Alert, s: &Settings) -> Option<&'static str> {
    match a {
        Alert::Break | Alert::Spent | Alert::Limit | Alert::Focus | Alert::Bedtime if !s.usage.on => {
            Some("Turn on usage tracking first")
        }
        Alert::Break | Alert::Spent | Alert::Limit if !s.health.on => Some("Turn on Health reminders first"),
        Alert::Bedtime if !s.health.sleep.on => Some("Turn on the sleep schedule first"),
        Alert::Browser if !s.usage.needs_browsers() => Some("Turn on website tracking first"),
        Alert::Update if !s.updates.look => Some("Turn on updates on the General page first"),
        _ => None,
    }
}

/// Something of this kind, as it would really look.
fn example(a: Alert, s: &Settings) -> Telling {
    const MINUTE: i64 = 60_000;
    let now = crate::win::clock::secs_of_day();
    let of = |n: Notice| Telling::new(a, n.texts(now), n.buttons(s.health.rest_later_mins)).with_third(n.third()).with_brief(n.brief(now));
    let plain = |title: &str, text: &str, buttons| Telling::new(a, [title.into(), text.into()], buttons);
    match a {
        Alert::TimeUp => plain("Time is up: 25 min timer", "", ["", "Start again"]).with_brief(Brief::new(a, "Time is up: 25 min", "")),
        Alert::Interval => plain("Another 5 min on the stopwatch", "", ["", ""]).with_brief(Brief::new(a, "Another 5 min", "")),
        Alert::Break => of(Notice::Break { used: i64::from(s.health.break_mins) * MINUTE }),
        Alert::Spent => {
            let secs = s.health.regular_secs.into();
            let title = format!("{} spent here today", countlet_core::care::in_words(secs));
            let time = spent_text(secs);
            let brief = Brief::new(a, format!("Spent {time}"), "");
            plain(&title, "Regular reminder", ["", ""]).with_brief(brief)
        }
        Alert::Limit => {
            let (name, title) = ("example.exe".into(), "an app".into());
            of(Notice::Limit { site: false, name, title, spent: 60 * MINUTE })
        }
        Alert::Focus => {
            let n = FocusNotice::Away { ms: i64::from(s.focus.list().away_secs) * 1000 };
            Telling::new(a, n.texts(), n.buttons()).with_brief(n.brief())
        }
        Alert::Bedtime => {
            let (bed, wake) = (s.health.sleep.bed, s.health.sleep.wake);
            of(Notice::Bedtime { bed, wake, late: false })
        }
        Alert::Failure => plain("This is only a test", "CountLet tells you here when something doesn't work.", ["Dismiss", "Open Settings"])
            .with_brief(Brief::new(a, "Something went wrong", "This is only a test")),
        Alert::Browser => plain("The extension in your browser has stopped", "This is only a test.", ["", "Open"])
            .with_brief(Brief::new(a, "Extension stopped", "This is only a test")),
        Alert::Update => plain("A new version is available", "This is only a test.", ["Later", "Install"])
            .with_brief(Brief::new(a, "New version", "This is only a test")),
    }
}

/// The countdown before what this alert is about begins by itself, and how long it is.
fn countdown(a: Alert, s: &Settings) -> Option<(Telling, u16)> {
    let used = i64::from(s.health.break_mins) * 60_000;
    match a {
        Alert::Break => Some((rest::countdown(&Notice::Break { used }, s.health.rest_later_mins), s.health.rest_notice_secs)),
        Alert::Limit => Some((reminders::warning("An app", 3_600_000), s.health.limit_warn_secs)),
        _ => None,
    }
}

impl AlertsPage {
    pub fn new(
        saved: Rc<Saved>,
        sounds: Rc<Sounds>,
        announcer: Rc<Announcer>,
        tracking: Rc<Tracking>,
        views: Rc<Views>,
        speaker: Rc<dyn Speaker>,
    ) -> Rc<Self> {
        let page = Rc::new_cyclic(|me| AlertsPage {
            me: Me::new(me),
            saved,
            sounds,
            announcer,
            tracking,
            views,
            speaker,
            rows: Rc::default(),
            open: Cell::default(),
            tried: Cell::default(),
            typed: Cell::default(),
            typed_time: Cell::default(),
        });
        page.sounds.trying_changed.connect(page.me.link(|p, ()| p.show_trying()));
        page
    }

    fn show_trying(&self) {
        let trying = self.sounds.is_trying();
        let ticklet = |a: Alert| {
            a.is_of_ticklet() && self.saved.settings().borrow().alerts.of(a).way == Way::TickLet
        };
        let face = trying && self.tried.get().is_some_and(ticklet);
        self.views.each(|l| {
            l.set_trying(trying);
            l.set_trying_face(face);
        });
    }

    fn turn(&self, i: i32, on: bool) {
        let Some(a) = at(&Alert::ALL, i) else { return };
        if let Some(why) = missing(a, &self.saved.settings().borrow()) {
            return self.speaker.say(why);
        }
        self.saved.settings().borrow_mut().turn_alert(a, on);
        // The thread that watches the time tells only what is wanted.
        self.tracking.sync();
        self.saved.changed();
    }

    fn open(&self, i: i32) {
        self.end_times();
        self.open.set(at(&Alert::ALL, i));
        let names = strings(self.sounds.of_windows().into_iter().map(|(_, name)| name));
        self.views.each(|l| l.set_windows_sounds(names.clone()));
        self.views.fill();
    }

    fn close(&self) {
        self.end_times();
        self.open.set(None);
        self.sounds.end_trying();
        self.views.fill();
    }

    /// Changes the one that is open.
    fn change(&self, f: impl FnOnce(&mut Look)) {
        if let Some(a) = self.open.get() {
            self.saved.set(|s| f(s.alerts.of_mut(a)));
        }
    }

    /// Chooses a sound, and lets the user hear it.
    fn choose_sound(&self, sound: Option<String>) {
        if sound.is_none() {
            self.sounds.silence();
        }
        self.change(|l| l.sound = sound);
        if let Some(a) = self.open.get() {
            self.hear(a);
        }
    }

    /// The boxes were left, or their window closes.
    fn end_keep(&self) {
        let Some((m, s)) = self.typed.take() else { return };
        let range = Alerts::KEEP;
        let secs = typed_secs((0, m, s)).clamp((*range.start()).into(), (*range.end()).into());
        self.saved.set(|s| s.alerts.keep_secs = secs as u16);
    }

    /// A time of the open alert was typed, and its boxes were left.
    fn end_times(&self) {
        let Some((i, (m, s))) = self.typed_time.take() else { return };
        let secs = typed_secs((0, m, s)).min(u16::MAX.into()) as u16;
        if let Some(t) = at(&Time::ALL, i) {
            self.change(|l| t.set(l, secs));
        }
    }

    fn hear(&self, a: Alert) {
        self.tried.set(Some(a));
        self.sounds.try_out(a);
    }

    /// The name of the file the user chose, nothing if they cancelled, or why it cannot be used.
    pub fn take_own(&self, result: Result<Option<String>, &'static str>) {
        let Some(a) = self.sounds.chosen() else { return };
        match result {
            Ok(None) => {}
            Ok(Some(name)) => {
                self.saved.set(|s| {
                    let l = s.alerts.of_mut(a);
                    (l.own, l.sound) = (Some(name), Some(OWN_SOUND.into()));
                });
            }
            Err(why) => self.speaker.say(why),
        }
    }

    fn example(&self, a: Alert) -> Telling {
        example(a, &self.saved.settings().borrow())
    }

    /// The alert that is open has another way to appear now. One that can be seen has changed already; otherwise an
    /// example shows it, without a sound.
    fn choose_way(&self, way: Way) {
        let Some(a) = self.open.get() else { return };
        self.change(|l| l.way = way);
        let by_itself = a.is_of_ticklet() && way == Way::TickLet;
        if !by_itself && !self.announcer.is_live(a) {
            self.announcer.show_example(self.example(a), None);
        }
    }

    fn choose_countdown(&self, way: Way) {
        let Some(a) = self.open.get() else { return };
        self.change(|l| l.countdown = Some(way));
        if !self.announcer.is_live(a) {
            self.show_countdown(a);
        }
    }

    fn show_countdown(&self, a: Alert) {
        let found = countdown(a, &self.saved.settings().borrow());
        if let Some((t, secs)) = found {
            self.announcer.show_countdown(t, Duration::from_secs(secs.into()));
        }
    }

    /// The same for what all alerts share. A short reminder is the example.
    fn choose_for_all(&self, way: Way, change: impl FnOnce(&mut Alerts)) {
        self.saved.set(|s| change(&mut s.alerts));
        if !Alert::ALL.iter().any(|a| self.announcer.is_live(*a)) {
            self.announcer.show_example(self.example(Alert::Spent), Some(way));
        }
    }

    /// Shows and sounds as the real one, wherever that would be.
    fn try_it(&self) {
        let Some(a) = self.open.get() else { return };
        self.hear(a);
        // A break that begins by itself only counts down.
        if a == Alert::Break && self.saved.settings().borrow().health.starts_alone() {
            return self.show_countdown(a);
        }
        let way = self.saved.settings().borrow().alerts.of(a).way;
        let by_itself = a.is_of_ticklet() && way == Way::TickLet;
        // The TickLet above the page shows that itself.
        if !by_itself {
            self.announcer.show_example(self.example(a), None);
        }
    }
}

impl Page for AlertsPage {
    fn connect(&self, l: &Live<'_>) {
        l.set_alerts(self.rows.clone().into());
        l.set_tones(strings(Tone::ALL.map(|t| t.name().into())));
        l.set_fittings(strings(Fitting::ALL.map(|f| f.name().into())));
        l.set_pill_places(strings(PillPlace::ALL.map(|p| p.name().into())));
        let f = self.me.link(|p, (i, on)| p.turn(i, on));
        l.on_turn_alert(move |i, on| f((i, on)));
        l.on_open_alert(self.me.link(AlertsPage::open));
        l.on_close_alert(self.me.call(AlertsPage::close));
        l.on_choose_way(self.me.link(|p, i| {
            if let Some(way) = at(&Way::ALL, i) {
                p.choose_way(way);
            }
        }));
        l.on_choose_countdown(self.me.link(|p, i| {
            if let Some(way) = at(&Way::ALL, i) {
                p.choose_countdown(way);
            }
        }));
        l.on_choose_tone(self.me.link(|p, i| {
            if let Some(t) = at(&Tone::ALL, i) {
                p.choose_sound(Some(t.id().into()));
            }
        }));
        l.on_choose_windows_sound(self.me.link(|p, i: i32| {
            let file = usize::try_from(i).ok().and_then(|i| p.sounds.of_windows().into_iter().nth(i));
            if let Some((file, _)) = file {
                p.choose_sound(Some(file));
            }
        }));
        l.on_no_sound(self.me.call(|p| p.choose_sound(None)));
        l.on_own_sound(self.me.call(|p| {
            if let (Some(owner), Some(a)) = (p.views.settings_in_view(), p.open.get()) {
                p.sounds.choose_own(owner, a);
            }
        }));
        l.on_set_pop_up(self.me.link(|p, on| p.change(|l| l.pop_up = on)));
        let f = self.me.link(|p, (i, time)| {
            // Another field was left without a word.
            if p.typed_time.get().is_some_and(|(before, _)| before != i) {
                p.end_times();
            }
            p.typed_time.set(at(&Time::ALL, i).map(|_| (i, time)));
            p.views.fill();
        });
        l.on_type_alert_time(move |i, m, s| f((i, (m, s))));
        l.on_end_alert_times(self.me.call(AlertsPage::end_times));
        l.on_ring_long(self.me.link(|p, on| p.change(|l| l.set_ring(if on { RINGS } else { 0 }))));
        l.on_set_in_quiet(self.me.link(|p, on| {
            p.change(|l| l.in_quiet = on);
            p.tracking.sync();
        }));
        l.on_try_alert(self.me.call(AlertsPage::try_it));
        l.on_set_volume(self.me.link(|p, n: i32| {
            p.saved.set(|s| s.alerts.volume = n.clamp(0, 100) as u8);
            p.hear(Alert::TimeUp);
        }));
        let f = self.me.link(|p, typed| {
            p.typed.set(Some(typed));
            p.views.fill();
        });
        l.on_type_keep(move |m, s| f((m, s)));
        l.on_end_keep(self.me.call(AlertsPage::end_keep));
        l.on_choose_pill_place(self.me.link(|p, i| {
            if let Some(place) = at(&PillPlace::ALL, i) {
                p.choose_for_all(Way::Pill, |a| a.place = place);
            }
        }));
        l.on_choose_fitting(self.me.link(|p, i| {
            if let Some(f) = at(&Fitting::ALL, i) {
                p.choose_for_all(Way::TickLet, |a| a.fitting = f);
            }
        }));
    }

    fn fill(&self, views: &Views) {
        let s = self.saved.settings().borrow();
        let row = |a: Alert| AlertRow {
            name: a.name().into(),
            note: note(a, &s).into(),
            way: s.alerts.of(a).way as i32,
            way_name: s.alerts.of(a).way.name().into(),
            sound: self.sounds.name(a).into(),
            on: s.has_alert(a),
            ready: missing(a, &s).is_none(),
        };
        put_all(&self.rows, Alert::ALL.map(row).into());
        let open = self.open.get();
        let (_, m, sec) = boxes(s.alerts.keep_secs.into());
        let (keep_min, keep_sec) = self.typed.get().unwrap_or((m, sec));
        views.each(|l| {
            l.set_volume(s.alerts.volume.into());
            l.set_keep_minutes(keep_min);
            l.set_keep_seconds(keep_sec);
            l.set_fitting(s.alerts.fitting as i32);
            l.set_pill_place(PillPlace::ALL.iter().position(|p| *p == s.alerts.place).unwrap_or(0) as i32);
            let Some(a) = open else { return l.set_alert(-1) };
            let look = s.alerts.of(a);
            let tone = look.sound.as_deref().and_then(Tone::find);
            let place = |found: Option<usize>| found.map_or(-1, |i| i as i32);
            l.set_alert_way(look.way as i32);
            l.set_alert_counts(countdown(a, &s).is_some());
            l.set_alert_countdown(look.countdown_way() as i32);
            l.set_alert_tone(place(tone.and_then(|t| Tone::ALL.iter().position(|o| *o == t))));
            l.set_alert_sound(self.sounds.name(a).into());
            let of_windows = self.sounds.of_windows();
            l.set_alert_windows(place(of_windows.iter().position(|(file, _)| Some(file) == look.sound.as_ref())));
            l.set_alert_pop_up(look.pop_up);
            l.set_alert_rings_long(look.ring_secs > 0);
            let typed = self.typed_time.get();
            let shown = |t: Time| {
                let (_, m, s) = boxes(t.of(look).into());
                let (minutes, seconds) = typed.filter(|(i, _)| at(&Time::ALL, *i) == Some(t)).map_or((m, s), |(_, t)| t);
                Minutes { minutes, seconds }
            };
            l.set_alert_least(shown(Time::Least));
            l.set_alert_most(shown(Time::Most));
            l.set_alert_ring(shown(Time::Ring));
            l.set_alert_in_quiet(look.in_quiet);
            l.set_alert(Alert::ALL.iter().position(|o| *o == a).unwrap_or(0) as i32);
        });
    }

    fn leave(&self, at: Place) {
        self.end_keep();
        self.end_times();
        if at == Place::Settings {
            self.open.set(None);
            self.sounds.end_trying();
        }
    }
}
