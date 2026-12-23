//! What each kind of click does, and the icon and message that go with it.

use crate::engine::{Mode, Refused, State};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Click {
    Plain,
    Shift,
    Ctrl,
    CtrlShift,
}

/// Time up uses the Ready column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    Running,
    Paused,
    Ready,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClickAction {
    Start,
    Resume,
    Pause,
    Restart,
    Stop,
    SwitchShape,
    Settings,
    NoAction,
}

impl ClickAction {
    pub const ALL: [ClickAction; 8] = [
        ClickAction::Start,
        ClickAction::Resume,
        ClickAction::Pause,
        ClickAction::Restart,
        ClickAction::Stop,
        ClickAction::SwitchShape,
        ClickAction::Settings,
        ClickAction::NoAction,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ClickAction::Start => "Start",
            ClickAction::Resume => "Resume",
            ClickAction::Pause => "Pause",
            ClickAction::Restart => "Restart",
            ClickAction::Stop => "Stop",
            ClickAction::SwitchShape => "Switch shape",
            ClickAction::Settings => "Settings",
            ClickAction::NoAction => "No action",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoverIcon {
    Play,
    Pause,
    Restart,
    Stop,
    Gear,
    Shape,
    GreyPause,
    GreyStop,
    GreyDot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    Timer,
    Stopwatch,
}

impl Click {
    pub const ALL: [Click; 4] = [Click::Plain, Click::Shift, Click::Ctrl, Click::CtrlShift];

    pub fn from_keys(ctrl: bool, shift: bool) -> Self {
        match (ctrl, shift) {
            (false, false) => Click::Plain,
            (false, true) => Click::Shift,
            (true, false) => Click::Ctrl,
            (true, true) => Click::CtrlShift,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Click::Plain => "Click",
            Click::Shift => "Shift + Click",
            Click::Ctrl => "Ctrl + Click",
            Click::CtrlShift => "Ctrl + Shift + Click",
        }
    }
}

impl Column {
    pub const ALL: [Column; 3] = [Column::Running, Column::Paused, Column::Ready];
}

impl From<State> for Column {
    fn from(s: State) -> Self {
        match s {
            State::Running => Column::Running,
            State::Paused => Column::Paused,
            State::Ready | State::TimeUp => Column::Ready,
        }
    }
}

/// One row per click, one column per state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClickTable([[ClickAction; 3]; 4]);

impl ClickTable {
    const DEFAULT: ClickTable = {
        use ClickAction::*;
        ClickTable([
            [Restart, Resume, Start],
            [Pause, Restart, NoAction],
            [Stop, Stop, NoAction],
            [Settings, Settings, Settings],
        ])
    };

    pub fn cell(&self, c: Click, col: Column) -> ClickAction {
        self.0[c as usize][col as usize]
    }

    /// Ctrl + click also ends the alert, unless the user chose something else for it.
    pub fn get(&self, c: Click, s: State) -> ClickAction {
        match self.cell(c, s.into()) {
            ClickAction::NoAction if c == Click::Ctrl && s == State::TimeUp => ClickAction::Stop,
            a => a,
        }
    }

    pub fn set(&mut self, c: Click, col: Column, a: ClickAction) {
        self.0[c as usize][col as usize] = a;
    }

    pub fn is_changed(&self, c: Click, col: Column) -> bool {
        self.cell(c, col) != Self::DEFAULT.cell(c, col)
    }

    pub fn reset_row(&mut self, c: Click) {
        self.0[c as usize] = Self::DEFAULT.0[c as usize];
    }
}

impl Default for ClickTable {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClickSetup {
    pub per_mode: bool,
    pub all: ClickTable,
    pub timer: ClickTable,
    pub stopwatch: ClickTable,
}

impl ClickSetup {
    pub fn table(&self, m: Mode) -> &ClickTable {
        match (self.per_mode, m) {
            (false, _) => &self.all,
            (true, Mode::Timer) => &self.timer,
            (true, Mode::Stopwatch) => &self.stopwatch,
        }
    }

    /// The setup that an edit for this mode changes.
    pub fn table_mut(&mut self, m: Mode) -> &mut ClickTable {
        match (self.per_mode, m) {
            (false, _) => &mut self.all,
            (true, Mode::Timer) => &mut self.timer,
            (true, Mode::Stopwatch) => &mut self.stopwatch,
        }
    }

    /// Starts both modes from the current shared setup.
    pub fn use_per_mode(&mut self) {
        self.timer = self.all;
        self.stopwatch = self.all;
        self.per_mode = true;
    }

    /// True when going back to one setup would lose something.
    pub fn needs_choice(&self) -> bool {
        self.per_mode && self.timer != self.stopwatch
    }

    pub fn use_all_modes(&mut self, keep: Keep) {
        self.all = match keep {
            Keep::Timer => self.timer,
            Keep::Stopwatch => self.stopwatch,
        };
        self.per_mode = false;
    }
}

pub fn hover_icon(a: ClickAction, c: Click, s: State) -> HoverIcon {
    let ready = Column::from(s) == Column::Ready;
    match a {
        ClickAction::Start | ClickAction::Resume if s == State::Running => HoverIcon::GreyDot,
        ClickAction::Resume if ready => HoverIcon::GreyDot,
        ClickAction::Start | ClickAction::Resume => HoverIcon::Play,
        ClickAction::Restart => HoverIcon::Restart,
        ClickAction::Pause if s == State::Running => HoverIcon::Pause,
        ClickAction::Pause => HoverIcon::GreyPause,
        ClickAction::Stop if s == State::Ready => HoverIcon::GreyStop,
        ClickAction::Stop => HoverIcon::Stop,
        ClickAction::SwitchShape => HoverIcon::Shape,
        ClickAction::Settings => HoverIcon::Gear,
        ClickAction::NoAction => match c {
            Click::Shift if ready => HoverIcon::GreyPause,
            Click::Ctrl if ready => HoverIcon::GreyStop,
            _ => HoverIcon::GreyDot,
        },
    }
}

/// `was_changed`: the user set this click to No Action, so the usual reason would be wrong.
pub fn no_action_message(c: Click, was_changed: bool, m: Mode) -> &'static str {
    match c {
        Click::Shift if !was_changed => refused_message(Refused::NothingToPause, m),
        Click::Ctrl if !was_changed => refused_message(Refused::AlreadyStopped, m),
        _ => "No action assigned",
    }
}

pub fn refused_message(r: Refused, m: Mode) -> &'static str {
    match (r, m) {
        (Refused::NothingToPause | Refused::AlreadyStopped, Mode::Timer) => "The timer isn't running",
        (Refused::NothingToPause | Refused::AlreadyStopped, Mode::Stopwatch) => "The stopwatch isn't running",
        (Refused::NothingToResume, Mode::Timer) => "The timer isn't paused",
        (Refused::NothingToResume, Mode::Stopwatch) => "The stopwatch isn't paused",
        (Refused::AlreadyRunning, Mode::Timer) => "The timer is already running",
        (Refused::AlreadyRunning, Mode::Stopwatch) => "The stopwatch is already running",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ClickAction as A;
    use State as S;

    #[test]
    fn defaults() {
        let t = ClickTable::default();
        for (click, want) in [
            (Click::Plain, [A::Restart, A::Resume, A::Start]),
            (Click::Shift, [A::Pause, A::Restart, A::NoAction]),
            (Click::Ctrl, [A::Stop, A::Stop, A::NoAction]),
            (Click::CtrlShift, [A::Settings, A::Settings, A::Settings]),
        ] {
            let got = [S::Running, S::Paused, S::Ready].map(|s| t.get(click, s));
            assert_eq!(got, want, "{click:?}");
            let time_up = if click == Click::Ctrl { A::Stop } else { want[2] };
            assert_eq!(t.get(click, S::TimeUp), time_up);
        }
    }

    #[test]
    fn held_keys_choose_the_click() {
        let got = [(false, false), (false, true), (true, false), (true, true)]
            .map(|(ctrl, shift)| Click::from_keys(ctrl, shift));
        assert_eq!(got, [Click::Plain, Click::Shift, Click::Ctrl, Click::CtrlShift]);
    }

    #[test]
    fn messages_name_the_mode() {
        use Mode::{Stopwatch, Timer};
        for (r, timer, stopwatch) in [
            (Refused::NothingToPause, "The timer isn't running", "The stopwatch isn't running"),
            (Refused::AlreadyStopped, "The timer isn't running", "The stopwatch isn't running"),
            (Refused::NothingToResume, "The timer isn't paused", "The stopwatch isn't paused"),
            (Refused::AlreadyRunning, "The timer is already running", "The stopwatch is already running"),
        ] {
            assert_eq!(refused_message(r, Timer), timer);
            assert_eq!(refused_message(r, Stopwatch), stopwatch);
        }
        assert_eq!(no_action_message(Click::Shift, false, Timer), "The timer isn't running");
        assert_eq!(no_action_message(Click::Ctrl, false, Stopwatch), "The stopwatch isn't running");
        assert_eq!(no_action_message(Click::Shift, true, Timer), "No action assigned");
        assert_eq!(no_action_message(Click::Plain, true, Stopwatch), "No action assigned");
    }

    #[test]
    fn click_names_start_every_word_with_a_capital() {
        assert_eq!(Click::ALL.map(Click::name), ["Click", "Shift + Click", "Ctrl + Click", "Ctrl + Shift + Click"]);
    }

    #[test]
    fn icons() {
        assert_eq!(hover_icon(A::NoAction, Click::Shift, S::Ready), HoverIcon::GreyPause);
        assert_eq!(hover_icon(A::NoAction, Click::Ctrl, S::Ready), HoverIcon::GreyStop);
        assert_eq!(hover_icon(A::NoAction, Click::Plain, S::Ready), HoverIcon::GreyDot);
        assert_eq!(hover_icon(A::NoAction, Click::Shift, S::Running), HoverIcon::GreyDot);
        assert_eq!(hover_icon(A::Start, Click::Plain, S::Ready), HoverIcon::Play);
        assert_eq!(hover_icon(A::Resume, Click::Plain, S::Paused), HoverIcon::Play);
        assert_eq!(hover_icon(A::Pause, Click::Shift, S::Running), HoverIcon::Pause);
        assert_eq!(hover_icon(A::Pause, Click::Plain, S::Ready), HoverIcon::GreyPause);
        assert_eq!(hover_icon(A::Stop, Click::Plain, S::Ready), HoverIcon::GreyStop);
        assert_eq!(hover_icon(A::Stop, Click::Ctrl, S::TimeUp), HoverIcon::Stop);
    }

    #[test]
    fn a_chosen_ctrl_click_wins_over_ending_the_alert() {
        let mut t = ClickTable::default();
        t.set(Click::Ctrl, Column::Ready, A::Start);
        assert_eq!(t.get(Click::Ctrl, S::TimeUp), A::Start);
    }

    #[test]
    fn row_reset() {
        let mut t = ClickTable::default();
        t.set(Click::Plain, Column::Running, A::Pause);
        t.set(Click::Ctrl, Column::Ready, A::Start);
        assert!(t.is_changed(Click::Plain, Column::Running));
        assert!(!t.is_changed(Click::Plain, Column::Paused));
        t.reset_row(Click::Plain);
        assert!(!t.is_changed(Click::Plain, Column::Running));
        assert!(t.is_changed(Click::Ctrl, Column::Ready));
    }

    #[test]
    fn per_mode_copies() {
        let mut c = ClickSetup::default();
        c.all.set(Click::Plain, Column::Running, A::Pause);
        c.use_per_mode();
        assert_eq!(c.table(Mode::Timer).get(Click::Plain, S::Running), A::Pause);
        assert_eq!(c.table(Mode::Stopwatch).get(Click::Plain, S::Running), A::Pause);
        assert!(!c.needs_choice());
        c.stopwatch.set(Click::Plain, Column::Running, A::Stop);
        assert!(c.needs_choice());
        assert_eq!(c.table(Mode::Timer).get(Click::Plain, S::Running), A::Pause);
        c.use_all_modes(Keep::Stopwatch);
        assert_eq!(c.table(Mode::Timer).get(Click::Plain, S::Running), A::Stop);
    }

    #[test]
    fn edits_reach_the_setup_in_use() {
        let mut c = ClickSetup::default();
        c.table_mut(Mode::Stopwatch).set(Click::Plain, Column::Ready, A::Stop);
        assert_eq!(c.table(Mode::Timer).cell(Click::Plain, Column::Ready), A::Stop);
        c.use_per_mode();
        c.table_mut(Mode::Stopwatch).set(Click::Plain, Column::Ready, A::Pause);
        assert_eq!(c.table(Mode::Timer).cell(Click::Plain, Column::Ready), A::Stop);
        assert_eq!(c.table(Mode::Stopwatch).cell(Click::Plain, Column::Ready), A::Pause);
    }

    #[test]
    fn every_action_has_its_own_name() {
        let names: std::collections::BTreeSet<_> = ClickAction::ALL.iter().map(|a| a.name()).collect();
        assert_eq!(names.len(), 8);
        assert_eq!(ClickAction::NoAction.name(), "No action");
    }
}
