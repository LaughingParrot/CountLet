//! Settings of earlier versions: what changes for whoever updates, so that nothing they chose is lost.

use crate::{
    alerts::Alert,
    settings::{second_shortcuts, Settings, Tour, WhenFull},
};

/// The version of the settings file that this CountLet writes.
pub const NOW: u32 = 6;

/// One step for each version, in order. A file of a later CountLet stays as it is.
const STEPS: [fn(&mut Settings); NOW as usize] = [to_1, to_2, to_3, to_4, to_5, to_6];

pub fn bring_up_to_date(s: &mut Settings) {
    for step in STEPS.iter().skip(s.version as usize) {
        step(s);
    }
    s.version = s.version.max(NOW);
}

/// Up to 1.0.1.
fn to_1(s: &mut Settings) {
    s.clicks.upgrade();
    // One switch was for both. Whoever had it off saw the widget in full screen as everywhere else.
    if !s.away.on {
        s.away.full = WhenFull::Normal;
    }
}

/// Up to 1.0.1 there was one sound, for the timer and the stopwatch.
fn to_2(s: &mut Settings) {
    let (sound, own) = (s.alert_sound.take(), s.own_sound.take());
    for a in [Alert::TimeUp, Alert::Interval] {
        let look = s.alerts.of_mut(a);
        look.own = own.clone();
        if let Some(sound) = &sound {
            look.sound = sound.clone();
        }
    }
}

/// Up to 1.1.0 only two actions had a shortcut of their own. Whoever never changed them gets the new ones.
fn to_3(s: &mut Settings) {
    if s.shortcuts == second_shortcuts() {
        s.shortcuts = Settings::default().shortcuts;
    }
}

/// Up to 1.2.0, turning usage tracking off turned off what needs it. Now that keeps its own switch, so nothing may begin
/// by itself that was off.
fn to_4(s: &mut Settings) {
    s.health.on &= s.usage.on;
    s.health.sleep.on &= s.usage.on;
}

/// Up to 1.2.0 there was no tour. Whoever knows CountLet already sees only what is new.
fn to_5(s: &mut Settings) {
    s.tour = Tour::News;
}

/// Up to 1.3.0 the click for the quick panel was called Settings. It still opens what it opened. And a background had one
/// colour for both themes. Whoever saw the tour sees what is new since then.
fn to_6(s: &mut Settings) {
    s.clicks.rename();
    s.ground = s.ground.for_both_themes();
    if s.tour == Tour::Seen {
        s.tour = Tour::News;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        clicks::{Click, ClickAction, ClickSetup, Column},
        settings::Command,
    };

    /// A file as 1.0.1 wrote it, with these parts.
    fn old(json: &str) -> Settings {
        let mut s: Settings = serde_json::from_str(json).unwrap();
        assert_eq!(s.version, 0);
        bring_up_to_date(&mut s);
        s
    }

    #[test]
    fn an_empty_file_gives_the_defaults() {
        assert_eq!(old("{}"), Settings { tour: Tour::News, ..Default::default() });
    }

    #[test]
    fn an_update_turns_nothing_on() {
        let health = r#""health":{"on":true,"sleep":{"on":true}}"#;
        let s = old(&format!("{{{health}}}"));
        assert!(!s.health.on && !s.health.sleep.on);
        let s = old(&format!(r#"{{{health},"usage":{{"on":true}}}}"#));
        assert!(s.health.on && s.health.sleep.on && s.health.quiet_on && !s.health.stops_tracking);
    }

    #[test]
    fn full_screen_stays_as_it_was_for_everyone() {
        for (on, full, want) in [
            (true, "Faint", WhenFull::Faint),
            (true, "Notify", WhenFull::Notify),
            (false, "Faint", WhenFull::Normal),
            (false, "Notify", WhenFull::Normal),
        ] {
            let s = old(&format!(r#"{{"away":{{"on":{on},"full":"{full}"}}}}"#));
            assert_eq!((s.away.on, s.away.full, s.away.is_active()), (on, want, on));
        }
    }

    #[test]
    fn the_first_clicks_follow_the_new_defaults() {
        let first = r#"[["Restart","Resume","Start"],["Pause","Restart","NoAction"],["Stop","Stop","NoAction"],["Settings","Settings","Settings"]]"#;
        assert_eq!(old(&format!(r#"{{"clicks":{{"all":{first},"timer":{first}}}}}"#)).clicks, ClickSetup::default());
        let changed = first.replacen("Restart", "Stop", 1);
        let s = old(&format!(r#"{{"clicks":{{"per_mode":true,"timer":{changed}}}}}"#));
        assert_eq!(s.clicks.timer.cell(Click::Plain, Column::Running), ClickAction::Stop);
        assert_eq!(s.clicks.timer.cell(Click::Shift, Column::Running), ClickAction::Pause, "the rest is the user's too");
    }

    #[test]
    fn a_click_still_opens_what_it_opened() {
        let table = r#"[["Settings","Resume","Start"],["Restart","Restart","NoAction"],["Stop","Stop","NoAction"],["Settings","NoAction","Settings"]]"#;
        let read = |version| {
            let mut s: Settings =
                serde_json::from_str(&format!(r#"{{"version":{version},"clicks":{{"all":{table}}}}}"#)).unwrap();
            bring_up_to_date(&mut s);
            [(Click::Plain, Column::Running), (Click::CtrlShift, Column::Paused), (Click::CtrlShift, Column::Ready)]
                .map(|(c, col)| s.clicks.all.cell(c, col))
        };
        assert_eq!(read(5), [ClickAction::QuickPanel, ClickAction::NoAction, ClickAction::QuickPanel]);
        assert_eq!(read(6), [ClickAction::Settings, ClickAction::NoAction, ClickAction::Settings], "now it is a choice");
    }

    #[test]
    fn whoever_took_a_tour_sees_what_is_new_and_nobody_twice() {
        let read = |version, tour: &str| {
            let mut s: Settings = serde_json::from_str(&format!(r#"{{"version":{version},"tour":"{tour}"}}"#)).unwrap();
            bring_up_to_date(&mut s);
            s.tour
        };
        assert_eq!(read(5, "Seen"), Tour::News);
        assert_eq!(read(5, "Welcome"), Tour::Welcome, "somebody new is still welcomed");
        assert_eq!(read(6, "Seen"), Tour::Seen);
    }

    #[test]
    fn the_sound_that_was_chosen_stays() {
        let of = |json: &str| {
            let s = old(json);
            assert_eq!((&s.alert_sound, &s.own_sound), (&None, &None), "it is in one place only");
            let [a, b] = [Alert::TimeUp, Alert::Interval].map(|a| s.alerts.of(a).clone());
            assert_eq!((&a.sound, &a.own), (&b.sound, &b.own));
            (a.sound, a.own)
        };
        assert_eq!(of(r#"{"alert_sound":"Alarm03.wav","own_sound":null}"#), (Some("Alarm03.wav".into()), None));
        assert_eq!(of(r#"{"alert_sound":null}"#), (None, None), "silence was a choice too");
        assert_eq!(of(r#"{"alert_sound":"<own>","own_sound":"a.mp3"}"#), (Some("<own>".into()), Some("a.mp3".into())));
        // A later file is never asked again.
        let s = Settings { version: 1, ..Default::default() };
        assert!(!serde_json::to_string(&s).unwrap().contains("alert_sound"));
    }

    #[test]
    fn untouched_shortcuts_become_the_new_ones_and_chosen_ones_stay() {
        let mut s = Settings { version: 2, shortcuts: second_shortcuts(), ..Settings::default() };
        bring_up_to_date(&mut s);
        assert_eq!(s.shortcuts, Settings::default().shortcuts);
        let mut chosen = second_shortcuts();
        chosen.insert(Command::Stop, None);
        let mut s = Settings { version: 2, shortcuts: chosen.clone(), ..Settings::default() };
        bring_up_to_date(&mut s);
        assert_eq!(s.shortcuts, chosen);
        // Whoever chooses the old ones now keeps them.
        let mut s = Settings { shortcuts: second_shortcuts(), ..Settings::default() };
        s.version = NOW;
        bring_up_to_date(&mut s);
        assert_eq!(s.shortcuts, second_shortcuts());
    }

    #[test]
    fn each_step_happens_once_and_never_for_a_later_file() {
        let mut s = Settings::default();
        s.away.on = false;
        for version in [NOW, NOW + 5, u32::MAX] {
            s.version = version;
            let before = s.clone();
            bring_up_to_date(&mut s);
            assert_eq!(s, before);
        }
    }
}
