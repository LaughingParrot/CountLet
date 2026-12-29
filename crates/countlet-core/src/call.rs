//! When a call begins and ends. Everything comes in as names and numbers, so nothing here needs Windows.

use std::collections::VecDeque;

const SECOND: i64 = 1000;
/// A call goes on for so long after its last sign, because a microphone or a camera is often let go for a moment.
pub const AFTER: i64 = 120 * SECOND;
/// Windows tells nothing for so long: then there is no sound system, and no call either.
const BLIND: i64 = 600 * SECOND;
/// A listed app is in a call if it can be heard in so many of the last seconds. A message only makes a short sound.
const LISTEN: i64 = 10 * SECOND;
const RINGS: usize = 5;

/// What Windows tells at one moment. Apps are file names in lower case.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Signs {
    /// They use a microphone or a camera.
    pub using: Vec<String>,
    /// They have a sound open, also if it is silent just now.
    pub sound: Vec<String>,
    /// An app that the user calls with can be heard. Nothing if none of them has a sound open.
    pub heard: Option<bool>,
    /// A website that the user calls with can be heard.
    pub site: bool,
}

#[derive(Debug, Default)]
pub struct Calls {
    /// The last answer. Nothing before the first look.
    on: Option<bool>,
    /// The apps that used a microphone or a camera in this call.
    with: Vec<String>,
    last: Option<i64>,
    /// When a listed app was heard, within the last seconds.
    rings: VecDeque<i64>,
    /// Since when Windows gives only errors.
    blind: Option<i64>,
    /// The user says that there is a call.
    said: bool,
    /// The user says that these are in no call. It counts until they let go of the microphone and the camera.
    refused: Vec<String>,
    /// The same for the sound of listed apps and websites, until it was quiet for a while: when it was heard last.
    sound_refused: Option<i64>,
}

impl Calls {
    /// Whether a call goes on. Call it whenever something may have changed, and again after `next`.
    pub fn look(&mut self, up: i64, signs: Option<&Signs>) -> bool {
        let on = match signs {
            Some(s) => {
                self.blind = None;
                self.see(up, s)
            }
            // When in doubt it is a call. What the user has said counts also without a sound system.
            None => {
                let recent = up - *self.blind.get_or_insert(up) < BLIND;
                self.said || recent && self.is_on()
            }
        };
        self.on = Some(on);
        on
    }

    /// Also a call before anything is known.
    pub fn is_on(&self) -> bool {
        self.said || self.on.unwrap_or(true)
    }

    fn see(&mut self, up: i64, s: &Signs) -> bool {
        self.refused.retain(|app| s.using.contains(app));
        let calling: Vec<_> = s.using.iter().filter(|app| !self.refused.contains(app)).cloned().collect();
        let goes_on = self.with.iter().any(|app| s.sound.contains(app));
        if !calling.is_empty() || goes_on || self.is_heard(up, s) {
            self.last = Some(up);
        }
        for app in calling {
            if !self.with.contains(&app) {
                self.with.push(app);
            }
        }
        let on = self.last.is_some_and(|t| up - t < AFTER);
        if !on {
            self.with.clear();
            self.last = None;
        }
        self.said || on
    }

    fn is_heard(&mut self, up: i64, s: &Signs) -> bool {
        let heard = s.site || s.heard == Some(true);
        if let Some(last) = &mut self.sound_refused {
            if heard {
                *last = up;
            }
            if up - *last < AFTER {
                return false;
            }
            self.sound_refused = None;
        }
        self.rings.retain(|t| up - t < LISTEN);
        // Looks can follow each other quickly, but only seconds count.
        if heard && self.rings.back().is_none_or(|t| up - t >= SECOND * 9 / 10) {
            self.rings.push_back(up);
        }
        // In a call that is known already, every sound of it counts.
        heard && self.last.is_some() || self.rings.len() >= RINGS
    }

    /// The user knows better. "No call" counts until the apps of now have let go of the microphone and the camera.
    pub fn say(&mut self, on: bool, up: i64, now: Option<&Signs>) {
        self.said = on;
        if !on {
            self.refused = now.map_or_else(|| self.with.clone(), |s| s.using.clone());
            self.sound_refused = Some(up);
            self.with.clear();
            self.rings.clear();
            self.last = None;
        }
        self.on = Some(on);
    }

    /// After how many milliseconds to look again although nothing was announced.
    pub fn next(&self, signs: Option<&Signs>) -> Option<i64> {
        let listens = signs.is_some_and(|s| s.site || s.heard.is_some());
        let listens = listens.then_some(if self.rings.is_empty() { 3 } else { 1 });
        let ends = (self.last.is_some() || self.sound_refused.is_some() || signs.is_none()).then_some(5);
        listens.into_iter().chain(ends).min().map(|n| n * SECOND)
    }
}

/// What the user is told in a call. It never names an app or website, because the screen may be shared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallNotice {
    BreakDue,
    /// The user wants to begin a break.
    BreakAsked,
    /// The call has begun in a break.
    BreakEnded,
    /// A limit of so many minutes that would cover its app or website.
    Limit { mins: u16 },
    /// The call has begun under a pause screen.
    Opened { site: bool },
}

impl CallNotice {
    pub fn is_about_break(self) -> bool {
        matches!(self, CallNotice::BreakDue | CallNotice::BreakAsked | CallNotice::BreakEnded)
    }

    /// The first line, and the second.
    pub fn texts(self) -> [String; 2] {
        let [a, b] = match self {
            CallNotice::BreakDue => ["Break due", "Waiting for call to end"],
            CallNotice::BreakAsked => ["On a call", "Break postponed"],
            CallNotice::BreakEnded => ["Call started", "Break postponed"],
            CallNotice::Limit { mins } => {
                let length = crate::status::short_length(u32::from(mins) * 60);
                return [format!("{length} limit reached"), "Call not affected".into()];
            }
            CallNotice::Opened { site: false } => ["Call started", "App unlocked"],
            CallNotice::Opened { site: true } => ["Call started", "Site unlocked"],
        };
        [a.into(), b.into()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signs(using: &[&str], sound: &[&str]) -> Signs {
        let all = |names: &[&str]| names.iter().map(|n| n.to_string()).collect();
        Signs { using: all(using), sound: all(sound), ..Default::default() }
    }

    fn heard(on: bool) -> Signs {
        Signs { heard: Some(on), ..Default::default() }
    }

    fn quiet() -> Calls {
        let mut c = Calls::default();
        assert!(!c.look(0, Some(&Signs::default())));
        c
    }

    #[test]
    fn the_microphone_makes_a_call() {
        let mut c = quiet();
        assert!(c.look(SECOND, Some(&signs(&["a.exe"], &[]))));
    }

    #[test]
    fn a_camera_alone_is_a_call_and_keeps_it() {
        let mut c = quiet();
        // The microphone is off, and nobody can be heard.
        let camera = signs(&["a.exe"], &[]);
        assert!((0..100).all(|i| c.look(i * 60 * SECOND, Some(&camera))));
        assert!(c.look(100 * 60 * SECOND, Some(&Signs::default())));
        assert!(!c.look(102 * 60 * SECOND, Some(&Signs::default())));
    }

    #[test]
    fn muted_but_still_playing_goes_on() {
        let mut c = quiet();
        c.look(0, Some(&signs(&["a.exe"], &["a.exe"])));
        assert!((1..720).all(|i| c.look(i * 5 * SECOND, Some(&signs(&[], &["a.exe"])))));
    }

    #[test]
    fn it_ends_two_minutes_after_the_last_sign() {
        let mut c = quiet();
        c.look(0, Some(&signs(&["a.exe"], &[])));
        assert!(c.look(119 * SECOND, Some(&Signs::default())));
        assert!(!c.look(121 * SECOND, Some(&Signs::default())));
    }

    #[test]
    fn other_sound_does_not_keep_it() {
        let mut c = quiet();
        c.look(0, Some(&signs(&["a.exe"], &["b.exe"])));
        assert!(!c.look(121 * SECOND, Some(&signs(&[], &["b.exe"]))));
        assert!(!c.look(122 * SECOND, Some(&signs(&[], &["a.exe"]))), "and it is over for good");
    }

    #[test]
    fn an_error_keeps_the_last_answer() {
        let mut c = quiet();
        assert!(!c.look(SECOND, None));
        c.look(0, Some(&signs(&["a.exe"], &[])));
        assert!(c.look(500 * SECOND, None) && c.look(1000 * SECOND, None));
        assert!(!c.look(1101 * SECOND, None), "without a sound system there is no call");
    }

    #[test]
    fn an_error_at_first_is_a_call() {
        let mut c = Calls::default();
        assert!(c.is_on() && c.look(0, None));
        assert!(!c.look(SECOND, Some(&Signs::default())));
    }

    #[test]
    fn a_message_sound_is_no_call() {
        let mut c = quiet();
        for i in 0..60 {
            assert!(!c.look(i * SECOND, Some(&heard(i % 10 < 2))), "{i}");
        }
    }

    #[test]
    fn ringing_and_only_listening_is_a_call() {
        let mut c = quiet();
        let on: Vec<_> = (0..6).map(|i| c.look(i * SECOND, Some(&heard(true)))).collect();
        assert_eq!(on, [false, false, false, false, true, true]);
        // Nobody speaks for a while.
        assert!(c.look(60 * SECOND, Some(&heard(false))) && c.look(90 * SECOND, Some(&heard(true))));
        assert!(c.look(200 * SECOND, Some(&heard(false))) && !c.look(211 * SECOND, Some(&heard(false))));
        // The same for a website, whose browser only says when its sound begins and ends.
        let site = Signs { site: true, ..Default::default() };
        let mut c = quiet();
        let on: Vec<_> = (1..=5).map(|s| c.look(s * SECOND, Some(&site))).collect();
        assert_eq!((on, c.next(Some(&site))), (vec![false, false, false, false, true], Some(SECOND)));
        let mut c = quiet();
        assert!((0..50).all(|i| !c.look(SECOND + i * 10, Some(&site))), "many looks are not many seconds");
    }

    #[test]
    fn not_a_call_counts_until_the_microphone_is_free() {
        let mut c = quiet();
        let tool = signs(&["tool.exe"], &["tool.exe"]);
        assert!(c.look(0, Some(&tool)));
        c.say(false, 0, Some(&tool));
        assert!(!c.is_on() && !c.look(SECOND, Some(&tool)));
        assert!(c.look(2 * SECOND, Some(&signs(&["tool.exe", "b.exe"], &[]))), "another one is a call");
        c.look(500 * SECOND, Some(&Signs::default()));
        assert!(c.look(501 * SECOND, Some(&tool)), "the next time it counts again");
    }

    #[test]
    fn the_user_says_that_there_is_a_call() {
        let mut c = quiet();
        c.say(true, 0, None);
        assert!(c.is_on() && c.look(9999 * SECOND, Some(&Signs::default())));
        c.say(false, 0, None);
        assert!(!c.look(10_000 * SECOND, Some(&Signs::default())));
        let mut c = quiet();
        c.say(true, 0, None);
        assert!(c.look(0, None) && c.look(9999 * SECOND, None), "also without a sound system");
        c.say(false, 9999 * SECOND, None);
        assert!(!c.look(10_000 * SECOND, None));
    }

    #[test]
    fn it_looks_again_only_if_there_is_a_reason() {
        let mut c = quiet();
        assert_eq!(c.next(Some(&Signs::default())), None);
        assert_eq!(c.next(None), Some(5 * SECOND));
        assert_eq!(c.next(Some(&heard(false))), Some(3 * SECOND));
        c.look(0, Some(&heard(true)));
        assert_eq!(c.next(Some(&heard(true))), Some(SECOND));
        c.look(0, Some(&signs(&["a.exe"], &[])));
        assert_eq!(c.next(Some(&signs(&["a.exe"], &[]))), Some(5 * SECOND));
    }

    #[test]
    fn a_notice_names_nothing() {
        assert_eq!(CallNotice::Limit { mins: 45 }.texts(), ["45 min limit reached", "Call not affected"]);
        assert_eq!(CallNotice::Opened { site: true }.texts()[1], "Site unlocked");
    }
}
