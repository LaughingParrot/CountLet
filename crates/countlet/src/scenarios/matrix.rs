//! Every alert, by what really brings it about, in every way and with every setting that has to do with it.

use super::desk::{scenario, Desk, SECOND};
use crate::{
    diag,
    usage::{browsers::Connected, Report},
    win::hub::News,
};
use countlet_core::{
    alerts::{Alert, Way},
    care::Notice,
    engine::{Action, Mode, State},
    focus::FocusNotice,
    geometry::Rect,
    health::Problem,
    settings::Pause,
    update::Release,
};

/// Where something can be seen.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Seen {
    /// TickLet itself shows it, with nothing beside it.
    Face,
    Tail,
    Pill,
    Card,
    Note,
}

#[derive(Debug, Clone, Copy)]
struct Case {
    way: Way,
    ticklet: bool,
    /// CountLet may use the notification centre.
    windows: bool,
    sound: bool,
    pop_up: bool,
    quiet: bool,
    in_quiet: bool,
    call: bool,
}

fn cases() -> Vec<Case> {
    let mut all = Vec::new();
    let places = [
        (Way::TickLet, true, false),
        (Way::TickLet, false, false),
        (Way::Pill, true, false),
        (Way::Pill, false, false),
        (Way::Banner, true, false),
        (Way::Banner, false, false),
        (Way::Windows, true, true),
        (Way::Windows, false, true),
        (Way::Windows, true, false),
    ];
    for (way, ticklet, windows) in places {
        for bits in 0..32 {
            let is = |n: i32| bits & (1 << n) != 0;
            all.push(Case { way, ticklet, windows, sound: is(0), pop_up: is(1), quiet: is(2), in_quiet: is(3), call: is(4) });
        }
    }
    all
}

/// The thread that watches the user's time has decided about these already.
fn is_decided(a: Alert) -> bool {
    matches!(a, Alert::Break | Alert::Spent | Alert::Limit | Alert::Focus | Alert::Bedtime)
}

/// They are still true later, so they wait. The time that is over is not.
fn waits(a: Alert) -> bool {
    matches!(a, Alert::Failure | Alert::Browser | Alert::Update)
}

fn wanted(a: Alert, c: Case) -> Seen {
    let own = matches!(a, Alert::TimeUp | Alert::Interval);
    match c.way {
        Way::TickLet if c.ticklet => if own { Seen::Face } else { Seen::Tail },
        Way::TickLet if a == Alert::TimeUp => Seen::Card,
        Way::TickLet | Way::Pill => Seen::Pill,
        Way::Windows if c.windows => Seen::Note,
        Way::Banner | Way::Windows => Seen::Card,
    }
}

fn seen(d: &Desk) -> Vec<Seen> {
    let all = [
        (Seen::Tail, d.win.tail.borrow().upgrade().is_some()),
        (Seen::Pill, d.win.pill.borrow().upgrade().is_some()),
        (Seen::Card, d.card().is_some()),
        (Seen::Note, d.win.notes.borrow().as_ref().is_some_and(|n| !n.is_empty())),
    ];
    all.into_iter().filter(|(_, on)| *on).map(|(s, _)| s).collect()
}

fn browsers(d: &Desk, all: &[&str]) {
    let all = all.iter().map(|e| Connected { exe: (*e).into(), private: None, ..Default::default() }).collect();
    d.news(News::Usage(Report::Browsers(all)));
}

/// Brings it about, and gives how many seconds it may take.
fn raise(d: &Desk, a: Alert) -> u32 {
    let tell = |r| d.news(News::Usage(r));
    match a {
        Alert::TimeUp | Alert::Interval => {
            d.app().timing.act(Action::Start);
            d.run(59 * SECOND);
            2
        }
        Alert::Break => {
            tell(Report::Notice(Notice::Break { used: 3_000_000 }));
            0
        }
        Alert::Spent => {
            tell(Report::Pill { secs: 1200, window: d.win.others().0 as isize });
            0
        }
        Alert::Limit => {
            tell(Report::Notice(Notice::Limit { site: false, name: "a.exe".into(), title: "A".into(), spent: 3_600_000 }));
            0
        }
        Alert::Focus => {
            tell(Report::FocusNotice(FocusNotice::Away { ms: 300_000 }, 0));
            0
        }
        Alert::Bedtime => {
            tell(Report::Notice(Notice::Bedtime { bed: 1410, wake: 420, late: false }));
            0
        }
        Alert::Failure => {
            diag::failed(Problem::SoundPlay, 1);
            5
        }
        Alert::Browser => {
            browsers(d, &["chrome.exe"]);
            browsers(d, &[]);
            22
        }
        Alert::Update => 12,
    }
}

/// Lets time pass until something can be seen.
fn wait(d: &Desk, secs: u32) -> Vec<Seen> {
    for _ in 0..secs * 4 {
        if !seen(d).is_empty() {
            break;
        }
        d.run(SECOND / 4);
    }
    seen(d)
}

fn new_version() -> Option<Release> {
    let digest = "ab".repeat(32);
    let json = format!(
        r#"{{"tag_name":"v999.0.0","draft":false,"prerelease":false,"assets":[{{"name":"CountLet-Setup.exe","size":9,"digest":"sha256:{digest}"}}]}}"#
    );
    Release::parse(json.as_bytes())
}

fn try_all(d: &Desk, a: Alert) {
    let mut wrong = Vec::new();
    // What the watching thread holds back never comes this far.
    for c in cases().into_iter().filter(|c| !is_decided(a) || c.in_quiet || !(c.quiet || c.call)) {
        d.win.in_call.set(false);
        d.win.notes.replace(c.windows.then(Vec::new));
        d.win.note_tags.borrow_mut().clear();
        d.win.open_apps.replace(vec!["chrome.exe".into()]);
        d.win.installed.set(a == Alert::Update);
        d.win.release.replace(new_version().filter(|_| a == Alert::Update));
        let until = Pause::Until(d.win.utc() + 5 * 3_600_000);
        d.prepare(|s| {
            (s.usage.on, s.usage.sites, s.health.on, s.health.sleep.on) = (true, true, true, true);
            (s.health.quiet_on, s.health.quiet_in_calls) = (true, true);
            (s.updates.look, s.updates.asked) = (a == Alert::Update, true);
            (s.duration_secs, s.stopwatch_every_secs, s.ticklet) = (60, 60, c.ticklet);
            s.mode = if a == Alert::Interval { Mode::Stopwatch } else { Mode::Timer };
            Alert::ALL.into_iter().for_each(|o| s.turn_alert(o, o == a));
            let l = s.alerts.of_mut(a);
            (l.way, l.pop_up, l.in_quiet) = (c.way, c.pop_up, c.in_quiet);
            l.sound = l.sound.take().or(Some("<calm bell>".into())).filter(|_| c.sound);
            s.health.paused_until = c.quiet.then_some(until);
        });
        d.open();
        d.win.show_other(Rect::new(200, 100, 800, 600), None);
        d.call(c.call);
        let (rung, popped) = (d.win.rung.get(), d.win.popped.get());
        let secs = raise(d, a);
        let mut now = wait(d, secs);
        let mut rang = d.win.rung.get() - rung;
        let held = !c.in_quiet && (c.quiet || c.call);
        if held {
            if !now.is_empty() || rang > 0 {
                wrong.push(format!("{c:?}: it does not wait: {now:?}, {rang} sounds"));
            }
            if waits(a) && now.is_empty() {
                d.app().stage.saved.set(|s| s.health.paused_until = None);
                d.call(false);
                now = wait(d, 180);
                rang = d.win.rung.get() - rung;
            }
        }
        if !held || waits(a) {
            let place = wanted(a, c);
            let right = if place == Seen::Face { now.is_empty() } else { now == [place] };
            let loud = u32::from(c.sound && (held || !c.call));
            let up = u32::from(place == Seen::Note && c.pop_up);
            if !right || rang != loud || d.win.popped.get() - popped != up {
                wrong.push(format!("{c:?}: {now:?} for {place:?}, {rang} sounds for {loud}, {} pop-ups for {up}", d.win.popped.get() - popped));
            }
        }
        if a == Alert::TimeUp && d.state() != State::TimeUp {
            wrong.push(format!("{c:?}: {:?}", d.state()));
        }
        d.win.in_call.set(false);
        d.app().announcer.take_back(a);
        d.run(SECOND);
        let left = seen(d).into_iter().filter(|s| *s != Seen::Note).collect::<Vec<_>>();
        assert!(left.is_empty(), "{c:?}: {left:?} was taken back");
        d.close();
    }
    assert!(wrong.is_empty(), "{a:?}: {} wrong\n{}", wrong.len(), wrong[..wrong.len().min(12)].join("\n"));
}

scenario!(time_up_in_every_way, closed |d| { try_all(d, Alert::TimeUp) });
scenario!(an_interval_in_every_way, closed |d| { try_all(d, Alert::Interval) });
scenario!(a_break_in_every_way, closed |d| { try_all(d, Alert::Break) });
scenario!(time_spent_in_every_way, closed |d| { try_all(d, Alert::Spent) });
scenario!(a_limit_in_every_way, closed |d| { try_all(d, Alert::Limit) });
scenario!(a_target_in_every_way, closed |d| { try_all(d, Alert::Focus) });
scenario!(bedtime_in_every_way, closed |d| { try_all(d, Alert::Bedtime) });
scenario!(a_failure_in_every_way, closed |d| { try_all(d, Alert::Failure) });
scenario!(a_lost_browser_in_every_way, closed |d| { try_all(d, Alert::Browser) });
scenario!(a_new_version_in_every_way, closed |d| { try_all(d, Alert::Update) });

scenario!(the_result_of_an_update_waits_too, closed |d| {
    for (version, title) in [(env!("CARGO_PKG_VERSION"), "CountLet is now version"), ("999.0.0", "couldn't be installed")] {
        let until = Pause::Until(d.win.utc() + 3_600_000);
        d.prepare(|s| {
            s.updates.installing = Some(version.into());
            s.health.paused_until = Some(until);
        });
        d.open();
        assert_eq!(wait(d, 90), [], "{version}: do not disturb");
        d.app().stage.saved.set(|s| s.health.paused_until = None);
        wait(d, 70);
        assert!(d.card_name().contains(title), "{version}: {:?}", d.card_name());
        assert_eq!(d.kept().updates.installing, None);
        d.app().announcer.take_back(Alert::Update);
        d.run(SECOND);
        d.close();
    }
});
