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

/// Noon at the start, and the user has not touched anything for a while.
struct Bench {
    care: Care,
    idle: i64,
    disturbed: bool,
    start: i64,
}

impl Bench {
    fn new(s: HealthSettings) -> Bench {
        let mut care = Care::default();
        care.set(s);
        Bench { care, idle: 60_000, disturbed: false, start: NOON }
    }

    fn front(&mut self, f: Front, up: i64) {
        self.care.front(f, up);
    }

    fn look(&mut self, up: i64) -> Step {
        let m = Moment { up, wall: up, of_day: (self.start + up).rem_euclid(DAY) };
        let disturbed = self.disturbed;
        self.care.look(m, self.idle, || disturbed)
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
    assert_eq!(b.look(51 * MIN).next, Some(49 * MIN), "ignored, it comes again after as much time");
    b.care.reply(&Reply::BreakLater, 52 * MIN);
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
    let mut s = on(|s| s.limits = vec![l]);
    change(&mut s);
    let mut b = Bench::new(s);
    b.front(app("a.exe"), 0);
    b
}

fn is_covered(b: &mut Bench, up: i64) -> bool {
    b.look(up).cover.is_some()
}

#[test]
fn the_pause_screen_comes_at_the_limit_instead_of_a_notice() {
    let mut b = pausing(|_| {});
    assert_eq!(b.look(0).next, Some(60 * MIN));
    let step = b.look(60 * MIN);
    assert_eq!(step.cover, Some(Cover { site: false, name: "a.exe".into(), title: "a".into(), spent: 60 * MIN }));
    assert_eq!((step.notice, step.next), (None, Some(HELD)));
    assert!(is_covered(&mut b, 61 * MIN));
}

#[test]
fn the_pause_screen_waits_for_a_pause_the_first_time() {
    let mut b = pausing(|_| {});
    b.idle = 1000;
    let step = b.look(60 * MIN);
    assert_eq!((step.cover, step.next), (None, Some(4000)));
    assert!(!is_covered(&mut b, 62 * MIN));
    assert!(is_covered(&mut b, 63 * MIN), "three minutes at most");
    assert!(is_covered(&mut b, 64 * MIN), "it does not go because the mouse moves");
    // Another app is free, and coming back does not give more time.
    b.front(app("b.exe"), 65 * MIN);
    assert!(!is_covered(&mut b, 65 * MIN));
    b.front(app("a.exe"), 66 * MIN);
    assert!(is_covered(&mut b, 66 * MIN));
}

#[test]
fn more_minutes_lift_the_pause_screen() {
    let mut b = pausing(|_| {});
    assert!(is_covered(&mut b, 60 * MIN));
    b.care.reply(&Reply::More { site: false, name: "a.exe".into() }, 62 * MIN);
    assert_eq!(b.look(62 * MIN), Step { next: Some(15 * MIN), ..Step::default() });
    b.idle = 0;
    assert!(!is_covered(&mut b, 77 * MIN), "it waits for a pause again");
    b.idle = 5000;
    assert!(is_covered(&mut b, 77 * MIN + 1));
}

#[test]
fn no_limit_until_midnight() {
    for pause in [true, false] {
        let mut b = pausing(|s| s.limits[0].pause = pause);
        let mut s = b.care.settings().clone();
        let step = b.look(60 * MIN);
        assert_eq!((step.cover.is_some(), step.notice.is_some()), (pause, !pause));
        s.limits[0].free_until = Some(12 * 60 * MIN);
        b.care.set(s.clone());
        let step = b.look(70 * MIN);
        assert_eq!((step.cover, step.notice), (None, None));
        // The user wants the limit back.
        s.limits[0].free_until = None;
        b.care.set(s);
        let step = b.look(80 * MIN);
        assert_eq!((step.cover.is_some(), step.notice.is_some()), (pause, !pause));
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
    assert_eq!((step.cover, step.next), (None, Some(HELD)));
    b.disturbed = false;
    assert!(is_covered(&mut b, 61 * MIN));
    // A call begins.
    b.disturbed = true;
    assert!(!is_covered(&mut b, 62 * MIN));
}

#[test]
fn the_pause_screen_for_a_website_leaves_the_others_alone() {
    let mut b = pausing(|s| s.limits = vec![Limit { site: true, name: "x.y".into(), title: "x.y".into(), mins: 1, pause: true, ..Default::default() }]);
    let site = |name: &str| Front { site: Some(name.into()), ..app("a.exe") };
    assert!(!is_covered(&mut b, 5 * MIN));
    b.front(site("x.y"), 5 * MIN);
    assert!(is_covered(&mut b, 6 * MIN));
    b.front(site("other.z"), 7 * MIN);
    assert!(!is_covered(&mut b, 7 * MIN));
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
    assert!(step.cover.is_some() && step.spent.is_none());
}
