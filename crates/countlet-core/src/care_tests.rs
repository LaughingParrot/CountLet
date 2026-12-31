use super::*;
use crate::settings::{HealthSettings, Limit};

const MIN: i64 = 60_000;
const NOON: i64 = 12 * 60 * MIN;

fn on(change: impl FnOnce(&mut HealthSettings)) -> HealthSettings {
    let mut s = HealthSettings { on: true, break_on: false, ..Default::default() };
    change(&mut s);
    s
}

fn limit(name: &str, mins: u16) -> Limit {
    Limit { site: false, name: name.into(), title: name.trim_end_matches(".exe").into(), mins, ..Default::default() }
}

fn app(name: &str) -> Front {
    Front { exe: name.into(), counted: true, site: None }
}

impl Step {
    fn is_covered(&self) -> bool {
        !self.covers.is_empty() && !self.lifted
    }
}

/// Noon at the start, and the user has not touched anything for a while.
struct Bench {
    care: Care,
    idle: i64,
    disturbed: bool,
    in_call: bool,
    start: i64,
}

impl Bench {
    fn new(s: HealthSettings) -> Bench {
        let mut care = Care::default();
        care.set(s);
        Bench { care, idle: 60_000, disturbed: false, in_call: false, start: NOON }
    }

    fn front(&mut self, f: Front, up: i64) {
        self.care.front(f, up);
    }

    fn look(&mut self, up: i64) -> Step {
        let m = Moment { up, wall: up, of_day: (self.start + up).rem_euclid(DAY) };
        let disturbed = self.disturbed;
        self.care.look(m, self.idle, self.in_call, || disturbed)
    }

    fn notice(&mut self, up: i64) -> Option<Notice> {
        self.look(up).notice
    }

    fn pill(&mut self, up: i64) -> Option<i64> {
        self.look(up).spent
    }
}

#[test]
fn the_pill_counts_in_steps_of_the_interval() {
    let mut b = Bench::new(on(|s| (s.regular_on, s.regular_secs) = (true, 5)));
    b.front(app("a.exe"), 0);
    assert_eq!(b.look(0), Step { next: Some(5000), ..Step::default() });
    assert_eq!(b.pill(4999), None);
    assert_eq!(b.pill(5000), Some(5));
    assert_eq!(b.look(5001).next, Some(4999));
    assert_eq!(b.pill(10_020), Some(10));
    assert_eq!(b.pill(15_000), Some(15));
}

#[test]
fn the_pill_goes_on_with_the_time_of_the_day() {
    let mut b = Bench::new(on(|s| (s.regular_on, s.regular_secs) = (true, 20 * 60)));
    b.care.seed([("a.exe".to_owned(), 50 * MIN)].into(), Default::default(), None, 0);
    b.front(app("A.exe"), 0);
    assert_eq!(b.look(0).next, Some(10 * MIN), "40 minutes are over already and not said again");
    b.front(app("b.exe"), 5 * MIN);
    assert_eq!(b.pill(24 * MIN), None);
    b.front(app("a.exe"), 24 * MIN);
    assert_eq!(b.pill(29 * MIN), Some(3600));
}

#[test]
fn the_pill_is_not_late() {
    let mut b = Bench::new(on(|s| (s.regular_on, s.regular_secs) = (true, 60)));
    b.disturbed = true;
    b.front(app("a.exe"), 0);
    assert_eq!(b.pill(MIN), None);
    b.disturbed = false;
    assert_eq!(b.pill(MIN + 500), None, "what was held back is over");
    assert_eq!(b.pill(2 * MIN), Some(120));
}

#[test]
fn both_reminders_can_be_seen_coming() {
    let mut b = Bench::new(on(|s| (s.regular_on, s.regular_secs, s.break_on, s.break_mins) = (true, 600, true, 50)));
    assert_eq!(b.care.ahead(0), Ahead::default(), "nobody is there");
    b.front(app("a.exe"), 0);
    assert_eq!(b.care.ahead(4 * MIN), Ahead { regular: Some(6 * MIN), rest: Some(46 * MIN) });
    // Another app has its own time, the break does not.
    b.front(app("b.exe"), 4 * MIN);
    assert_eq!(b.care.ahead(5 * MIN), Ahead { regular: Some(9 * MIN), rest: Some(45 * MIN) });
    b.front(app("a.exe"), 5 * MIN);
    assert_eq!(b.care.ahead(5 * MIN).regular, Some(6 * MIN));
    // One that the user excluded has none.
    b.front(Front { counted: false, ..app("secret.exe") }, 6 * MIN);
    assert_eq!(b.care.ahead(6 * MIN), Ahead { regular: None, rest: Some(44 * MIN) });
    assert_eq!(b.care.ahead(51 * MIN).rest, Some(0), "it waits for a good moment");
    b.care.stop(52 * MIN);
    assert_eq!(b.care.ahead(52 * MIN), Ahead::default());
}

#[test]
fn apps_without_the_pill() {
    let mut s = on(|s| (s.regular_on, s.regular_secs) = (true, 60));
    s.regular_except.add("a.exe");
    let mut b = Bench::new(s);
    b.front(app("a.exe"), 0);
    assert_eq!(b.look(5 * MIN), Step::default());
    b.front(Front { counted: false, ..app("secret.exe") }, 5 * MIN);
    assert_eq!(b.look(9 * MIN), Step::default(), "an excluded app is not counted at all");
    b.front(app("c.exe"), 9 * MIN);
    assert_eq!(b.pill(10 * MIN), Some(60));
}

#[test]
fn another_interval_starts_without_a_word() {
    let mut b = Bench::new(on(|s| (s.regular_on, s.regular_secs) = (true, 600)));
    b.front(app("a.exe"), 0);
    b.look(0);
    b.care.set(on(|s| (s.regular_on, s.regular_secs) = (true, 60)));
    assert_eq!(b.look(5 * MIN + 1000), Step { next: Some(59_000), ..Step::default() });
}

#[test]
fn a_limit_is_said_once_and_again_after_more_time() {
    let mut b = Bench::new(on(|s| s.limits = vec![limit("a.exe", 60)]));
    b.front(app("a.exe"), 0);
    assert_eq!(b.look(0).next, Some(60 * MIN));
    let said = Notice::Limit { site: false, name: "a.exe".into(), title: "a".into(), spent: 60 * MIN };
    assert_eq!(b.notice(60 * MIN), Some(said.clone()));
    assert_eq!(b.look(80 * MIN), Step::default());
    b.care.reply(&Reply::More { site: false, name: "a.exe".into() }, 80 * MIN);
    assert_eq!(b.look(80 * MIN).next, Some(15 * MIN));
    let again = Notice::Limit { site: false, name: "a.exe".into(), title: "a".into(), spent: 95 * MIN };
    assert_eq!(b.notice(95 * MIN), Some(again));
    // A higher limit is a new one.
    b.care.set(on(|s| s.limits = vec![limit("a.exe", 120)]));
    assert!(b.notice(120 * MIN).is_some());
}

#[test]
fn a_limit_for_a_website() {
    let mut l = limit("video.example", 10);
    l.site = true;
    let mut b = Bench::new(on(|s| s.limits = vec![l]));
    let page = |site: Option<&str>| Front { site: site.map(str::to_owned), ..app("browser.exe") };
    b.front(page(Some("video.example")), 0);
    b.front(page(None), 6 * MIN);
    assert_eq!(b.look(20 * MIN), Step::default());
    b.front(page(Some("video.example")), 20 * MIN);
    assert_eq!(b.look(20 * MIN).next, Some(4 * MIN));
    assert!(matches!(b.notice(24 * MIN), Some(Notice::Limit { site: true, spent, .. }) if spent == 10 * MIN));
    assert_eq!(b.care.spent(&limit("browser.exe", 1), 24 * MIN), 24 * MIN);
}

#[test]
fn a_break_starts_the_count_over() {
    let mut b = Bench::new(on(|s| (s.break_on, s.break_mins) = (true, 50)));
    b.front(app("a.exe"), 0);
    b.care.stop(10 * MIN);
    b.front(app("b.exe"), 14 * MIN);
    assert_eq!(b.look(14 * MIN).next, Some(36 * MIN), "four minutes are no break");
    assert_eq!(b.notice(50 * MIN), Some(Notice::Break { used: 50 * MIN }));
    assert_eq!(b.look(51 * MIN).next, Some(MIN / 2));
    assert!(b.notice(51 * MIN + MIN / 2).is_some(), "ignored, it comes once more soon");
    assert_eq!(b.look(51 * MIN + MIN / 2).next, Some(50 * MIN), "ignored again, it comes after as much time");
    b.care.reply(&Reply::BreakLater(10), 52 * MIN);
    assert_eq!(b.notice(62 * MIN), Some(Notice::Break { used: 62 * MIN }));
    b.care.stop(63 * MIN);
    b.front(app("a.exe"), 68 * MIN);
    assert_eq!(b.look(68 * MIN).next, Some(50 * MIN));
}

#[test]
fn time_in_an_excluded_app_is_no_break() {
    let mut b = Bench::new(on(|s| (s.break_on, s.break_mins) = (true, 50)));
    b.front(Front { counted: false, ..app("x.exe") }, 0);
    assert!(b.notice(50 * MIN).is_some());
}

#[test]
fn an_earlier_stretch_counts_after_a_restart() {
    let mut b = Bench::new(on(|s| (s.break_on, s.break_mins) = (true, 50)));
    b.care.seed(Default::default(), Default::default(), Some(30 * MIN), 0);
    b.front(app("a.exe"), 0);
    assert_eq!(b.look(0).next, Some(20 * MIN));
}

#[test]
fn it_waits_for_a_pause_but_not_for_ever() {
    let mut b = Bench::new(on(|s| (s.break_on, s.break_mins) = (true, 50)));
    b.front(app("a.exe"), 0);
    b.idle = 1000;
    assert_eq!(b.look(50 * MIN), Step { next: Some(4000), ..Step::default() });
    assert_eq!(b.look(52 * MIN).notice, None);
    assert!(b.notice(53 * MIN).is_some());

    let mut b = Bench::new(on(|s| (s.break_on, s.break_mins) = (true, 50)));
    b.front(app("a.exe"), 0);
    b.idle = 0;
    assert_eq!(b.notice(50 * MIN), None);
    b.front(app("b.exe"), 51 * MIN);
    assert_eq!(b.look(51 * MIN), Step { next: Some(700), ..Step::default() });
    assert!(b.notice(51 * MIN + 700).is_some(), "a change of app is a pause");
}

#[test]
fn a_window_that_is_in_front_for_a_moment_does_not_end_do_not_disturb() {
    let mut b = Bench::new(on(|s| (s.break_on, s.break_mins) = (true, 50)));
    b.front(app("film.exe"), 0);
    b.disturbed = true;
    assert_eq!(b.notice(50 * MIN), None);
    // Another app comes up over the film by itself, while the user only watches.
    b.disturbed = false;
    b.front(app("popup.exe"), 51 * MIN);
    assert_eq!(b.look(51 * MIN + 60), Step { next: Some(640), ..Step::default() });
    b.front(app("film.exe"), 51 * MIN + 100);
    b.disturbed = true;
    assert_eq!(b.notice(51 * MIN + 100), None);
    assert_eq!(b.notice(51 * MIN + 900), None);
    b.disturbed = false;
    b.front(app("a.exe"), 60 * MIN);
    assert_eq!(b.notice(60 * MIN + 100), None);
    assert!(b.notice(60 * MIN + 700).is_some());
}

#[test]
fn do_not_disturb_holds_and_gives_only_the_most_important() {
    let mut b = Bench::new(on(|s| {
        (s.break_on, s.break_mins) = (true, 50);
        s.limits = vec![limit("a.exe", 55)];
    }));
    b.disturbed = true;
    b.front(app("a.exe"), 0);
    assert_eq!(b.look(60 * MIN), Step { next: Some(MIN), ..Step::default() });
    b.disturbed = false;
    assert!(matches!(b.notice(61 * MIN), Some(Notice::Limit { .. })));
    assert_eq!(b.notice(70 * MIN), None, "the break is not said on top of it");
}

#[test]
fn five_minutes_between_two() {
    let mut b = Bench::new(on(|s| {
        (s.break_on, s.break_mins) = (true, 50);
        s.limits = vec![limit("a.exe", 49)];
    }));
    b.front(app("a.exe"), 0);
    assert!(matches!(b.notice(49 * MIN), Some(Notice::Limit { .. })));
    assert_eq!(b.look(50 * MIN), Step { next: Some(4 * MIN), ..Step::default() });
    assert!(matches!(b.notice(54 * MIN), Some(Notice::Break { .. })));
}

fn sleeper(change: impl FnOnce(&mut HealthSettings)) -> Bench {
    let mut s = HealthSettings::default();
    (s.sleep.on, s.sleep.notify, s.sleep.before) = (true, true, true);
    change(&mut s);
    // 22:00
    Bench { start: 22 * 60 * MIN, ..Bench::new(s) }
}

#[test]
fn bedtime() {
    let mut b = sleeper(|_| {});
    b.front(app("a.exe"), 0);
    assert_eq!(b.look(0).next, Some(60 * MIN));
    assert_eq!(b.notice(60 * MIN), Some(Notice::BedtimeSoon { bed: 1410 }));
    assert_eq!(b.look(61 * MIN).next, Some(29 * MIN));
    assert_eq!(b.notice(90 * MIN), Some(Notice::Bedtime { bed: 1410, wake: 420, late: false }));
    assert_eq!(b.look(91 * MIN).next, Some(29 * MIN));
    assert_eq!(b.notice(120 * MIN), Some(Notice::Bedtime { bed: 1410, wake: 420, late: true }));
    b.care.reply(&Reply::NotTonight, 121 * MIN);
    // 5:00, and then the next evening.
    assert_eq!(b.notice(420 * MIN), None);
    assert_eq!(b.notice(1000 * MIN), None);
    assert_eq!(b.notice(1500 * MIN), Some(Notice::BedtimeSoon { bed: 1410 }));
}

#[test]
fn nothing_about_bedtime_unless_wanted() {
    let mut b = sleeper(|s| (s.sleep.notify, s.sleep.before) = (false, false));
    b.front(app("a.exe"), 0);
    assert_eq!(b.look(200 * MIN), Step::default());
    let mut b = sleeper(|s| s.sleep.on = false);
    b.front(app("a.exe"), 0);
    assert_eq!(b.look(200 * MIN), Step::default());
}

#[test]
fn nobody_there_nothing_to_say() {
    let mut b = Bench::new(on(|s| (s.regular_on, s.regular_secs) = (true, 60)));
    b.front(app("a.exe"), 0);
    // Found out later: the user left after half a minute.
    b.care.stop(30_000);
    assert_eq!(b.look(10 * MIN), Step::default());
    assert_eq!(b.care.spent(&limit("a.exe", 1), 10 * MIN), 30_000);
}

#[test]
fn a_new_day_begins_at_zero() {
    let mut b = Bench::new(on(|s| s.limits = vec![limit("a.exe", 10)]));
    b.front(app("a.exe"), 0);
    assert!(b.notice(10 * MIN).is_some());
    b.care.new_day();
    b.care.seed(Default::default(), Default::default(), None, 20 * MIN);
    b.front(app("a.exe"), 20 * MIN);
    assert!(b.notice(30 * MIN).is_some());
}

#[test]
fn words() {
    for (secs, text) in [
        (5, "Spent 5 seconds"),
        (60, "Spent 1 minute"),
        (1200, "Spent 20 minutes"),
        (3600, "Spent 1 hour"),
        (4800, "Spent 1 hour 20 minutes"),
        (7325, "Spent 2 hours 2 minutes 5 seconds"),
    ] {
        assert_eq!(format!("Spent {}", in_words(secs)), text);
    }
    let l = Notice::Limit { site: false, name: "v.exe".into(), title: "Video player".into(), spent: 60 * MIN + 900 };
    assert_eq!(l.texts(0), ["Time limit reached", "You have used Video player for 1 hour today."].map(str::to_owned));
    assert_eq!(Notice::Break { used: 50 * MIN }.texts(0)[1], "You have used the computer for 50 minutes.");
    let bed = |late| Notice::Bedtime { bed: 1410, wake: 420, late }.texts(23 * 3600 + 59 * 60);
    assert_eq!(bed(false), ["It is 11:30 PM, your bedtime", "You planned to wake up at 7:00 AM."].map(str::to_owned));
    assert_eq!(bed(true), ["It is 11:59 PM", "Your bedtime was 11:30 PM. You planned to wake up at 7:00 AM."].map(str::to_owned));
}

/// Every look that has nothing to do costs battery.
#[test]
fn it_sleeps_long_after_a_notice() {
    let mut s = on(|s| (s.break_on, s.break_mins, s.regular_on) = (true, 50, true));
    s.limits = vec![limit("x.exe", 60)];
    (s.sleep.on, s.sleep.notify) = (true, true);
    let mut b = Bench::new(s);
    // 25 minutes after bedtime.
    b.start = 23 * 60 * MIN + 55 * MIN;
    b.front(app("a.exe"), 0);
    let (mut up, mut looks) = (0, 0);
    while up < 20 * MIN {
        let step = b.look(up);
        looks += 1;
        assert!(looks < 20, "{up}: {step:?}");
        up += step.next.unwrap();
    }
}

fn pausing(change: impl FnOnce(&mut HealthSettings)) -> Bench {
    let mut l = limit("a.exe", 60);
    l.pause = true;
    // Most tests need no warning.
    let mut s = on(|s| (s.limits, s.limit_warn_secs) = (vec![l], 0));
    change(&mut s);
    let mut b = Bench::new(s);
    b.front(app("a.exe"), 0);
    b
}

/// The end of the warning, which begins with the first look.
fn is_covered_after_a_warning(b: &mut Bench, up: i64) -> bool {
    let first = b.look(up);
    assert!(first.covers.is_empty() && first.warning.is_some_and(|w| w.since == up && w.long == 10_000), "at {up}");
    !b.look(up + 9_999).is_covered() && b.look(up + 10_000).is_covered()
}

fn is_covered(b: &mut Bench, up: i64) -> bool {
    b.look(up).is_covered()
}

#[test]
fn the_pause_screen_comes_at_the_limit_instead_of_a_notice() {
    let mut b = pausing(|_| {});
    assert_eq!(b.look(0).next, Some(60 * MIN));
    let step = b.look(60 * MIN);
    assert_eq!(step.covers, [Cover { site: false, name: "a.exe".into(), title: "a".into(), spent: 60 * MIN }]);
    assert_eq!((step.notice, step.next), (None, Some(HELD)));
    assert!(is_covered(&mut b, 61 * MIN));
}

#[test]
fn the_pause_screen_is_announced_the_first_time() {
    let mut b = pausing(|s| s.limit_warn_secs = 10);
    // Working on doesn't put it off.
    b.idle = 0;
    assert_eq!(b.look(60 * MIN).next, Some(10_000));
    assert!(is_covered(&mut b, 60 * MIN + 10_000));
    assert!(is_covered(&mut b, 64 * MIN), "it does not go because the mouse moves");
    // It stays while another app is used, and coming back does not give more time.
    b.front(app("b.exe"), 65 * MIN);
    assert!(is_covered(&mut b, 65 * MIN));
    b.front(app("a.exe"), 66 * MIN);
    assert!(is_covered(&mut b, 66 * MIN));
}

#[test]
fn leaving_the_app_stops_the_warning_and_coming_back_begins_it_again() {
    let mut b = pausing(|s| s.limit_warn_secs = 10);
    assert!(b.look(60 * MIN).warning.is_some());
    b.front(app("b.exe"), 60 * MIN + 5000);
    let step = b.look(60 * MIN + 5000);
    assert_eq!((step.warning, step.covers.len()), (None, 0));
    assert!(!is_covered(&mut b, 62 * MIN));
    b.front(app("a.exe"), 63 * MIN);
    assert!(is_covered_after_a_warning(&mut b, 63 * MIN + SETTLED));
}

#[test]
fn nothing_is_covered_at_waking() {
    let mut b = pausing(|s| s.limit_warn_secs = 10);
    assert!(b.look(60 * MIN).warning.is_some());
    // The computer slept from here.
    b.care.stop(60 * MIN + 2000);
    b.front(app("a.exe"), 90 * MIN);
    assert!(is_covered_after_a_warning(&mut b, 90 * MIN + SETTLED));
}

#[test]
fn saying_no_ends_the_warning() {
    let mut b = pausing(|s| s.limit_warn_secs = 10);
    assert!(b.look(60 * MIN).warning.is_some());
    b.care.reply(&Reply::More { site: false, name: "a.exe".into() }, 60 * MIN + 5000);
    let step = b.look(60 * MIN + 5000);
    assert_eq!((step.warning, step.covers.len(), step.next), (None, 0, Some(15 * MIN)));
    // A call and do not disturb end it too.
    for quiet in [false, true] {
        let mut b = pausing(|s| s.limit_warn_secs = 10);
        assert!(b.look(60 * MIN).warning.is_some());
        (b.in_call, b.disturbed) = (!quiet, quiet);
        assert_eq!(b.look(60 * MIN + 5000).warning, None);
        (b.in_call, b.disturbed) = (false, false);
        assert!(is_covered_after_a_warning(&mut b, 62 * MIN));
    }
}

#[test]
fn a_new_length_of_the_warning_counts_at_once() {
    let mut b = pausing(|s| s.limit_warn_secs = 60);
    b.look(60 * MIN);
    let mut s = b.care.settings().clone();
    s.limit_warn_secs = 5;
    b.care.set(s);
    assert_eq!(b.look(60 * MIN + 2000).warning.unwrap().long, 5000);
    assert!(is_covered(&mut b, 60 * MIN + 5000));
}

#[test]
fn a_limit_that_is_reached_in_the_background_waits_for_its_app() {
    let mut b = pausing(|_| {});
    b.care.seed([("a.exe".to_owned(), 70 * MIN)].into(), Default::default(), None, 0);
    b.front(app("b.exe"), 0);
    assert_eq!(b.look(MIN), Step::default());
    b.front(app("a.exe"), 2 * MIN);
    assert!(!is_covered(&mut b, 2 * MIN));
    assert!(is_covered(&mut b, 2 * MIN + SETTLED));
}

#[test]
fn two_apps_are_covered_at_once_and_lifted_one_by_one() {
    let mut b = pausing(|s| {
        s.limits.push(Limit { pause: true, ..limit("b.exe", 10) });
    });
    assert!(is_covered(&mut b, 60 * MIN));
    b.front(app("b.exe"), 61 * MIN);
    assert_eq!(b.look(71 * MIN).covers.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["a.exe", "b.exe"]);
    b.care.reply(&Reply::More { site: false, name: "b.exe".into() }, 72 * MIN);
    assert_eq!(b.look(72 * MIN).covers.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["a.exe"]);
    assert_eq!(b.look(87 * MIN).covers.len(), 2, "fifteen minutes later");
    // Nobody is there, and both stay.
    b.care.stop(88 * MIN);
    assert_eq!(b.look(200 * MIN).covers.len(), 2);
    let mut s = b.care.settings().clone();
    s.limits.remove(0);
    b.care.set(s.clone());
    assert_eq!(b.look(200 * MIN).covers.len(), 1);
    s.on = false;
    b.care.set(s);
    assert_eq!(b.look(200 * MIN), Step::default());
}

fn site_limit(name: &str, mins: u16) -> Limit {
    Limit { site: true, pause: true, title: name.into(), ..limit(name, mins) }
}

fn page(browser: &str, site: &str) -> Front {
    Front { site: Some(site.into()), ..app(browser) }
}

#[test]
fn the_private_windows_of_one_browser_can_have_a_limit_of_their_own() {
    let mut b = Bench::new(on(|s| s.set_limit(Limit { pause: true, ..site_limit("private:a.exe", 1) })));
    b.care.settings.limit_warn_secs = 0;
    let private = |exe: &str| Front { site: Some("private:windows".into()), ..app(exe) };
    b.front(private("b.exe"), 0);
    assert!(b.look(2 * MIN).covers.is_empty(), "another browser");
    b.front(private("A.exe"), 2 * MIN);
    assert!(b.look(2 * MIN + MIN / 2).covers.is_empty());
    let covers = b.look(3 * MIN + 1).covers;
    assert_eq!(covers.len(), 1);
    assert!(cover_of(&covers, "a.exe", Some("private:windows")).is_some());
    assert!(cover_of(&covers, "b.exe", Some("private:windows")).is_none() && cover_of(&covers, "a.exe", Some("a.org")).is_none());
}

/// The browser has a limit as an app, and a website in it has its own.
#[test]
fn private_windows_share_one_limit_and_cover_nothing_else() {
    let mut b = Bench::new(on(|s| s.set_limit(Limit { pause: true, ..site_limit("private:windows", 1) })));
    b.care.settings.limit_warn_secs = 0;
    let shows = |exe: &str, site: Option<&str>| Front { site: site.map(Into::into), ..app(exe) };
    b.front(shows("a.exe", Some("private:windows")), 0);
    b.front(shows("b.exe", Some("private:windows")), MIN / 2);
    let covers = b.look(MIN + 1).covers;
    assert_eq!(covers.len(), 1);
    assert!(cover_of(&covers, "c.exe", Some("private:windows")).is_some());
    assert!([None, Some("a.org"), Some("page:wallet")].iter().all(|s| cover_of(&covers, "a.exe", *s).is_none()));
}

#[test]
fn a_website_obeys_its_limit_and_that_of_the_browser() {
    for turned in [false, true] {
        let mut limits = vec![Limit { pause: true, ..limit("web.exe", 60) }, site_limit("v.example", 30)];
        if turned {
            limits.reverse();
        }
        let mut b = Bench::new(on(|s| (s.limits, s.limit_warn_secs) = (limits, 0)));
        let shown = |b: &mut Bench, up: i64, exe: &str, site: Option<&str>| {
            let step = b.look(up);
            cover_of(&step.covers, exe, site).map(|c| c.name.clone())
        };
        b.front(page("web.exe", "v.example"), 0);
        // The limit of the website comes first and leaves the other pages alone.
        assert_eq!(shown(&mut b, 30 * MIN, "web.exe", Some("v.example")).as_deref(), Some("v.example"));
        assert_eq!(shown(&mut b, 30 * MIN, "web.exe", Some("other.example")), None);
        b.front(page("web.exe", "other.example"), 30 * MIN);
        // Then the browser's covers all of them.
        for site in [Some("other.example"), Some("v.example"), None] {
            assert_eq!(shown(&mut b, 60 * MIN, "web.exe", site).as_deref(), Some("web.exe"), "{site:?}");
        }
        // The same website in another browser has only its own.
        assert_eq!(shown(&mut b, 60 * MIN, "fox.exe", Some("v.example")).as_deref(), Some("v.example"));
        assert_eq!(shown(&mut b, 60 * MIN, "fox.exe", Some("other.example")), None);
        // Lifting one leaves the other.
        b.care.reply(&Reply::More { site: false, name: "web.exe".into() }, 61 * MIN);
        assert_eq!(shown(&mut b, 61 * MIN, "web.exe", Some("v.example")).as_deref(), Some("v.example"));
        assert_eq!(shown(&mut b, 61 * MIN, "web.exe", Some("other.example")), None);
        b.care.reply(&Reply::More { site: true, name: "v.example".into() }, 61 * MIN);
        assert_eq!(shown(&mut b, 61 * MIN, "web.exe", Some("v.example")), None);
    }
}

#[test]
fn one_notifies_and_the_other_covers() {
    let mut site = site_limit("v.example", 30);
    site.pause = false;
    let mut b = Bench::new(on(|s| (s.limits, s.limit_warn_secs) = (vec![Limit { pause: true, ..limit("web.exe", 30) }, site], 0)));
    b.front(page("web.exe", "v.example"), 0);
    let step = b.look(30 * MIN);
    assert_eq!((step.covers.len(), step.notice.is_some()), (1, true));
}

#[test]
fn a_private_window_counts_only_for_the_browser() {
    let mut b = Bench::new(on(|s| s.limits = vec![limit("web.exe", 30), site_limit("v.example", 1)]));
    b.front(app("web.exe"), 0);
    let step = b.look(30 * MIN);
    assert_eq!((step.covers.len(), step.notice.is_some()), (0, true));
}

#[test]
fn a_limit_for_an_address_holds_for_everything_below_it() {
    let mut b = Bench::new(on(|s| (s.limits, s.limit_warn_secs) = (vec![site_limit("g.example", 30), site_limit("g.example/images", 10)], 0)));
    let time = |b: &Bench, name: &str, up: i64| b.care.spent(&site_limit(name, 1), up) / MIN;
    b.front(page("web.exe", "mail.g.example"), 0);
    b.front(page("fox.exe", "g.example/images/a"), 10 * MIN);
    b.front(page("web.exe", "notg.example"), 15 * MIN);
    assert_eq!((time(&b, "g.example", 20 * MIN), time(&b, "g.example/images", 20 * MIN)), (15, 5));
    b.front(page("web.exe", "g.example/images"), 20 * MIN);
    let step = b.look(25 * MIN);
    assert_eq!(cover_of(&step.covers, "web.exe", Some("g.example/images")).unwrap().name, "g.example/images");
    assert!(cover_of(&step.covers, "web.exe", Some("g.example")).is_none());
    let step = b.look(35 * MIN);
    assert_eq!(cover_of(&step.covers, "web.exe", Some("g.example/images")).unwrap().name, "g.example", "the wider one");
}

#[test]
fn more_minutes_lift_the_pause_screen() {
    let mut b = pausing(|_| {});
    assert!(is_covered(&mut b, 60 * MIN));
    b.care.reply(&Reply::More { site: false, name: "a.exe".into() }, 62 * MIN);
    assert_eq!(b.look(62 * MIN), Step { next: Some(15 * MIN), ..Step::default() });
    assert!(is_covered(&mut b, 77 * MIN));
}

#[test]
fn no_limit_until_midnight() {
    for pause in [true, false] {
        let mut b = pausing(|s| s.limits[0].pause = pause);
        let mut s = b.care.settings().clone();
        let step = b.look(60 * MIN);
        assert_eq!((!step.covers.is_empty(), step.notice.is_some()), (pause, !pause));
        s.limits[0].free_until = Some(12 * 60 * MIN);
        b.care.set(s.clone());
        let step = b.look(70 * MIN);
        assert_eq!((step.covers.len(), step.notice), (0, None));
        // The user wants the limit back.
        s.limits[0].free_until = None;
        b.care.set(s);
        let step = b.look(80 * MIN);
        assert_eq!((!step.covers.is_empty(), step.notice.is_some()), (pause, !pause));
    }
    let mut l = limit("a.exe", 60);
    l.free_until = Some(100 * 60 * MIN);
    assert!(!l.is_free(0), "a day at most");
    assert!(l.is_free(99 * 60 * MIN) && !l.is_free(100 * 60 * MIN));
}

#[test]
fn no_pause_screen_while_the_user_must_not_be_disturbed() {
    let mut b = pausing(|_| {});
    b.disturbed = true;
    let step = b.look(60 * MIN);
    assert_eq!((step.covers.len(), step.next), (0, Some(HELD)));
    b.disturbed = false;
    assert!(is_covered(&mut b, 61 * MIN));
    // A call begins.
    b.disturbed = true;
    let step = b.look(62 * MIN);
    assert!(step.lifted && step.covers.len() == 1);
    // It ends while another app is in front.
    b.front(app("b.exe"), 63 * MIN);
    b.disturbed = false;
    assert!(is_covered(&mut b, 64 * MIN));
}

#[test]
fn the_pause_screen_for_a_website_leaves_the_others_alone() {
    let mut b = pausing(|s| s.limits = vec![Limit { site: true, name: "x.y".into(), title: "x.y".into(), mins: 1, pause: true, ..Default::default() }]);
    let site = |name: &str| Front { site: Some(name.into()), ..app("a.exe") };
    assert!(!is_covered(&mut b, 5 * MIN));
    b.front(site("x.y"), 5 * MIN);
    assert!(is_covered(&mut b, 6 * MIN));
    b.front(site("other.z"), 7 * MIN);
    let step = b.look(7 * MIN);
    assert!(cover_of(&step.covers, "a.exe", Some("other.z")).is_none());
    assert!(cover_of(&step.covers, "a.exe", Some("x.y")).is_some(), "another window may still show it");
}

#[test]
fn a_change_of_the_kind_starts_the_limit_again() {
    let mut b = pausing(|s| s.limits[0].pause = false);
    assert!(b.notice(60 * MIN).is_some());
    let mut s = b.care.settings().clone();
    s.limits[0].pause = true;
    b.care.set(s.clone());
    assert!(is_covered(&mut b, 61 * MIN));
    s.on = false;
    b.care.set(s);
    assert!(!is_covered(&mut b, 62 * MIN));
}

#[test]
fn a_new_day_lifts_the_pause_screen() {
    let mut b = pausing(|_| {});
    assert!(is_covered(&mut b, 60 * MIN));
    b.care.new_day();
    b.care.seed(Default::default(), Default::default(), None, 61 * MIN);
    assert_eq!(b.look(61 * MIN), Step { next: Some(60 * MIN), ..Step::default() });
}

#[test]
fn nothing_else_is_said_over_the_pause_screen() {
    let mut b = pausing(|s| (s.regular_on, s.regular_secs) = (true, 60));
    b.look(59 * MIN);
    let step = b.look(60 * MIN);
    assert!(!step.covers.is_empty() && step.spent.is_none());
}

#[test]
fn a_covered_app_in_the_background_does_not_silence_the_others() {
    let mut b = pausing(|s| (s.regular_on, s.regular_secs) = (true, 60));
    b.look(60 * MIN);
    b.front(app("b.exe"), 60 * MIN);
    b.look(60 * MIN);
    assert_eq!(b.pill(61 * MIN), Some(60));
}

#[test]
fn a_break_never_comes_just_because_its_time_was_changed() {
    let mut b = Bench::new(on(|s| s.limits = vec![limit("a.exe", 60)]));
    b.idle = 0;
    b.front(app("a.exe"), 0);
    assert!(b.notice(63 * MIN).is_none(), "a limit waits for a pause");
    assert!(b.notice(66 * MIN).is_some());
    let mut s = b.care.settings().clone();
    (s.break_on, s.break_mins) = (true, 50);
    b.care.set(s.clone());
    assert_eq!((b.notice(66 * MIN), b.care.next_break(66 * MIN)), (None, Some(50 * MIN)));
    // Neither with a shorter time, nor with another length of the break.
    s.break_mins = 40;
    b.care.set(s.clone());
    assert_eq!((b.notice(70 * MIN), b.care.next_break(70 * MIN)), (None, Some(40 * MIN)));
    s.rest_mins = 7;
    b.care.set(s.clone());
    assert_eq!((b.notice(90 * MIN), b.care.next_break(90 * MIN)), (None, Some(40 * MIN)));
    b.idle = 60_000;
    assert_eq!(b.notice(130 * MIN), Some(Notice::Break { used: 130 * MIN }));
    // The second one comes within two minutes, although the user goes on typing.
    b.idle = 0;
    let mut up = 130 * MIN;
    while b.notice(up).is_none() {
        up += 1000;
    }
    assert!((MIN..2 * MIN).contains(&(up - 130 * MIN)), "{up}");
}

#[test]
fn break_reminders_closer_than_the_usual_distance() {
    let mut b = Bench::new(on(|s| (s.break_on, s.break_mins) = (true, 2)));
    b.front(app("a.exe"), 0);
    let mut said = Vec::new();
    for up in (0..12 * MIN).step_by(1000) {
        if b.notice(up).is_some() {
            said.push(up / 1000);
        }
    }
    assert_eq!(said, [120, 210, 330, 420, 540, 630]);
    // Seen: no second one.
    b.care.reply(&Reply::BreakSeen, 12 * MIN);
    assert_eq!(b.look(12 * MIN).next, Some(2 * MIN));
}

#[test]
fn what_may_be_told_during_do_not_disturb_is_told() {
    let mut b = Bench::new(on(|s| {
        (s.break_on, s.break_mins, s.regular_on, s.regular_secs) = (true, 50, true, 600);
        s.passes = [Alert::Break].into();
    }));
    b.disturbed = true;
    b.front(app("a.exe"), 0);
    assert_eq!(b.pill(10 * MIN), None);
    let step = b.look(50 * MIN);
    assert_eq!((step.spent, step.notice), (None, Some(Notice::Break { used: 50 * MIN })));
}

#[test]
fn a_limit_in_do_not_disturb_covers_if_it_may() {
    let mut b = pausing(|s| s.passes = [Alert::Limit].into());
    b.disturbed = true;
    b.front(app("a.exe"), 0);
    assert!(is_covered(&mut b, 60 * MIN));
}

#[test]
fn notices_of_limits_can_be_turned_off_but_not_the_pause_screen() {
    let mut b = Bench::new(on(|s| {
        s.no_limit_notices = true;
        s.limits = vec![limit("a.exe", 1), Limit { pause: true, ..limit("b.exe", 1) }];
        s.limit_warn_secs = 0;
    }));
    b.front(app("a.exe"), 0);
    assert_eq!(b.notice(9 * MIN), None);
    b.front(app("b.exe"), 9 * MIN);
    assert!(b.look(11 * MIN).is_covered());
}

#[test]
fn every_notice_has_a_short_text() {
    let short = |n: Notice| n.brief(0).in_one();
    assert_eq!(short(Notice::Break { used: 50 * MIN }), "Time for a break? · 50 min at the computer");
    assert_eq!(short(Notice::Limit { site: false, name: "a".into(), title: "A".into(), spent: 80 * MIN }), "Time limit reached · 1 h 20 min today · A");
    assert_eq!(short(Notice::BedtimeSoon { bed: 1410 }), "Bedtime at 11:30 PM · Time to finish up");
    let bed = |late| Notice::Bedtime { bed: 1410, wake: 420, late }.brief(23 * 3600 + 59 * 60).in_one();
    assert_eq!([bed(false), bed(true)], ["It is your bedtime · Wake up at 7:00 AM", "It is 11:59 PM · Your bedtime was 11:30 PM"]);
}

#[test]
fn the_time_on_a_pill_is_short() {
    assert_eq!(spent_text(4110), "1 h 8 min 30 s");
    assert_eq!([spent_text(3600), spent_text(1200), spent_text(5)], ["1 h", "20 min", "5 s"]);
}

/// "No app limit or break can bring an overlay in between": no setting changes that.
#[test]
fn a_call_is_never_covered_whatever_the_settings() {
    for quiet in [false, true] {
        let mut b = Bench::new(on(|s| {
            s.limits = vec![Limit { pause: true, ..limit("a.exe", 45) }];
            (s.break_on, s.break_mins, s.quiet_in_calls, s.limit_warn_secs) = (true, 50, quiet, 0);
            s.passes = Alert::ALL.into();
        }));
        b.front(app("a.exe"), 0);
        b.look(0);
        b.in_call = true;
        let step = b.look(45 * MIN);
        assert!(step.covers.is_empty());
        assert_eq!(step.calls, [CallNotice::Limit { mins: 45 }]);
        assert!(b.look(46 * MIN).calls.is_empty(), "once is enough");
        let step = b.look(50 * MIN);
        assert_eq!((step.calls, step.notice), (vec![CallNotice::BreakDue], None));
        assert_eq!(b.look(60 * MIN), Step { next: Some(HELD), ..Step::default() });
        b.in_call = false;
        let step = b.look(61 * MIN);
        assert!(step.is_covered(), "after the call");
        assert!(matches!(step.notice, Some(Notice::Break { .. })), "{:?}", step.notice);
    }
}

#[test]
fn a_call_opens_what_is_covered() {
    let mut b = Bench::new(on(|s| (s.limits, s.limit_warn_secs) = (vec![Limit { pause: true, ..limit("a.exe", 45) }], 0)));
    b.front(app("a.exe"), 0);
    assert!(b.look(45 * MIN).is_covered());
    b.in_call = true;
    let step = b.look(45 * MIN + 1);
    assert!(step.covers.is_empty());
    assert_eq!(step.calls, [CallNotice::Opened { site: false }]);
    assert!(b.look(46 * MIN).calls.is_empty(), "its limit is not said as well");
}

#[test]
fn a_break_that_a_call_has_ended_is_not_said_twice() {
    let mut b = Bench::new(on(|s| (s.break_on, s.break_mins) = (true, 50)));
    b.front(app("a.exe"), 0);
    b.look(50 * MIN);
    b.care.reply(&Reply::BreakLater(2), 50 * MIN);
    b.in_call = true;
    b.look(50 * MIN + 100);
    assert!(b.look(53 * MIN).calls.is_empty());
}

#[test]
fn a_break_that_was_refused_in_a_call_is_not_said_again() {
    let mut b = Bench::new(on(|s| (s.break_on, s.break_mins) = (true, 50)));
    b.front(app("a.exe"), 0);
    b.look(0);
    b.in_call = true;
    b.look(MIN);
    b.care.reply(&Reply::BreakLater(2), 50 * MIN);
    assert!(b.look(53 * MIN).calls.is_empty());
}

#[test]
fn alerts_are_quiet_only_on_that_website() {
    let on_site = |name: &str| Front { exe: "browser.exe".into(), counted: true, site: Some(name.into()) };
    let mut b = Bench::new(on(|s| {
        (s.regular_on, s.regular_secs) = (true, 60);
        s.own_off_sites.add("a.org");
        for name in ["a.org", "b.org"] {
            s.set_limit(Limit { site: true, name: name.into(), title: name.into(), mins: 1, ..Default::default() });
        }
    }));
    b.front(on_site("a.org"), 0);
    let step = b.look(2 * MIN);
    assert_eq!((step.spent, step.notice), (None, None));
    b.front(on_site("b.org"), 2 * MIN);
    let step = b.look(3 * MIN);
    assert_eq!(step.spent, Some(180), "it is the browser's own time");
    assert!(matches!(step.notice, Some(Notice::Limit { name, .. }) if name == "b.org"));
}

#[test]
fn a_silent_app_says_nothing_of_its_limit() {
    let mut b = Bench::new(on(|s| {
        s.regular_except.add("a.exe");
        s.limits = vec![limit("a.exe", 1), limit("b.exe", 1)];
    }));
    b.front(app("a.exe"), 0);
    assert_eq!(b.notice(5 * MIN), None);
    b.front(app("b.exe"), 5 * MIN);
    assert!(b.notice(10 * MIN).is_some());
}

#[test]
fn a_break_comes_where_alerts_or_tracking_are_off() {
    for counted in [true, false] {
        let mut b = Bench::new(on(|s| {
            (s.break_on, s.break_mins) = (true, 30);
            s.regular_except.add("a.exe");
        }));
        b.front(Front { counted, ..app("a.exe") }, 0);
        assert!(matches!(b.notice(31 * MIN), Some(Notice::Break { .. })), "counted: {counted}");
    }
}

#[test]
fn a_break_that_may_come_does_not_wait_for_an_alert_that_may_not() {
    let mut s = on(|s| (s.break_on, s.break_mins) = (true, 50));
    s.limits.push(limit("a.exe", 30));
    s.passes.insert(Alert::Break);
    let mut b = Bench::new(s);
    b.front(app("a.exe"), 0);
    b.disturbed = true;
    assert_eq!(b.notice(30 * MIN), None);
    assert_eq!(b.notice(50 * MIN), Some(Notice::Break { used: 50 * MIN }));
    // The limit is still told once that is possible.
    b.disturbed = false;
    assert!(matches!(b.notice(56 * MIN), Some(Notice::Limit { .. })));
}

#[test]
fn who_stays_away_after_a_break_is_not_at_the_computer() {
    let mut b = Bench::new(on(|s| (s.break_on, s.break_mins) = (true, 50)));
    b.front(app("a.exe"), 0);
    b.care.reply(&Reply::BreakSeen, 50 * MIN);
    b.care.stop(50 * MIN);
    b.care.reply(&Reply::BreakTaken, 55 * MIN);
    b.front(app("a.exe"), 75 * MIN);
    assert_eq!(b.care.next_break(75 * MIN), Some(50 * MIN));
}

#[test]
fn a_skipped_break_comes_again_after_the_whole_time() {
    let mut b = Bench::new(on(|s| (s.break_on, s.break_mins) = (true, 50)));
    b.front(app("a.exe"), 0);
    assert!(b.notice(50 * MIN).is_some());
    b.care.reply(&Reply::BreakSeen, 53 * MIN);
    assert_eq!(b.care.next_break(53 * MIN), Some(50 * MIN));
    b.care.reply(&Reply::BreakLater(25), 53 * MIN);
    b.idle = 0;
    assert_eq!(b.notice(78 * MIN), None);
    assert!(b.notice(78 * MIN + 20_000).is_some(), "at most a moment later, also while the user types");
}

/// Each reminder, with and without do not disturb and a call, and whether it may come then.
#[test]
fn every_reminder_follows_do_not_disturb() {
    for a in [Alert::Break, Alert::Spent, Alert::Limit, Alert::Bedtime] {
        for bits in 0..8 {
            let is = |n: i32| bits & (1 << n) != 0;
            let (disturbed, in_call, passes) = (is(0), is(1), is(2));
            let mut b = Bench::new(on(|s| {
                match a {
                    Alert::Break => (s.break_on, s.break_mins) = (true, 50),
                    Alert::Spent => (s.regular_on, s.regular_secs) = (true, 50 * 60),
                    Alert::Limit => s.limits = vec![limit("a.exe", 50)],
                    _ => (s.sleep.on, s.sleep.notify) = (true, true),
                }
                s.passes = passes.then_some(a).into_iter().collect();
            }));
            // The bedtime is at half past eleven.
            b.start = 22 * 60 * MIN + 45 * MIN;
            (b.disturbed, b.in_call) = (disturbed, in_call);
            b.front(app("a.exe"), 0);
            b.look(0);
            let told = |s: &Step| if a == Alert::Spent { s.spent.is_some() } else { s.notice.as_ref().is_some_and(|n| n.alert() == a) };
            let comes = passes || !(disturbed || in_call);
            // No break begins in a call. That it waits is said.
            let comes = comes && !(a == Alert::Break && in_call);
            let step = b.look(50 * MIN);
            assert_eq!(told(&step), comes, "{a:?}: disturbed {disturbed}, call {in_call}, passes {passes}");
            (b.disturbed, b.in_call) = (false, false);
            let later = (51..60).any(|m| told(&b.look(m * MIN)));
            // The time in an app matters only at that moment.
            // Without an answer a break is said once more.
            assert_eq!(later, a == Alert::Break || !comes && a != Alert::Spent, "{a:?}: later, {disturbed}, {in_call}, {passes}");
        }
    }
}
