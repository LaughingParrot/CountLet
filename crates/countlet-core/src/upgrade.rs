//! Settings of earlier versions: what changes for whoever updates, so that nothing they chose is lost.

use crate::settings::{Settings, WhenFull};

/// The version of the settings file that this CountLet writes.
pub const NOW: u32 = 1;

/// One step for each version, in order. A file of a later CountLet stays as it is.
const STEPS: [fn(&mut Settings); NOW as usize] = [to_1];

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clicks::{Click, ClickAction, ClickSetup, Column};

    /// A file as 1.0.1 wrote it, with these parts.
    fn old(json: &str) -> Settings {
        let mut s: Settings = serde_json::from_str(json).unwrap();
        assert_eq!(s.version, 0);
        bring_up_to_date(&mut s);
        s
    }

    #[test]
    fn an_empty_file_gives_the_defaults() {
        assert_eq!(old("{}"), Settings::default());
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
