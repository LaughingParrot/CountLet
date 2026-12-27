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
    QuickPanel,
    Settings,
    NoAction,
}

impl ClickAction {
    pub fn name(self) -> &'static str {
        match self {
            ClickAction::Start => "Start",
            ClickAction::Resume => "Resume",
            ClickAction::Pause => "Pause",
            ClickAction::Restart => "Restart",
            ClickAction::Stop => "Stop",
            ClickAction::SwitchShape => "Switch shape",
            ClickAction::QuickPanel => "Quick panel",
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

    /// What makes sense in this state. Nothing else can be chosen.
    pub fn actions(self) -> &'static [ClickAction] {
        use ClickAction::*;
        match self {
            Column::Running => &[Pause, Restart, Stop, SwitchShape, QuickPanel, Settings, NoAction],
            Column::Paused => &[Resume, Restart, Stop, SwitchShape, QuickPanel, Settings, NoAction],
            Column::Ready => &[Start, SwitchShape, QuickPanel, Settings, NoAction],
        }
    }

    /// The nearest sensible action. Earlier versions let every action be chosen everywhere.
    fn sensible(self, a: ClickAction) -> ClickAction {
        match (self, a) {
            (Column::Paused, ClickAction::Start) => ClickAction::Resume,
            (Column::Ready, ClickAction::Restart) => ClickAction::Start,
            (col, a) if col.actions().contains(&a) => a,
            _ => ClickAction::NoAction,
        }
    }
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
            [Pause, Resume, Start],
            [Restart, Restart, NoAction],
            [Stop, Stop, NoAction],
            [QuickPanel, QuickPanel, QuickPanel],
        ])
    };

    /// The defaults up to version 1.0.1.
    const FIRST: ClickTable = {
        use ClickAction::*;
        ClickTable([
            [Restart, Resume, Start],
            [Pause, Restart, NoAction],
            [Stop, Stop, NoAction],
            [Settings, Settings, Settings],
        ])
    };

    /// A table of an earlier version: an untouched one follows the new defaults, and a changed one stays the user's.
    fn upgraded(self) -> ClickTable {
        if self == Self::FIRST {
            return Self::DEFAULT;
        }
        let mut t = self;
        for c in Click::ALL {
            for col in Column::ALL {
                t.set(c, col, col.sensible(t.cell(c, col)));
            }
        }
        t
    }

    /// Up to 1.3.0 what opened the quick panel was called Settings.
    fn renamed(self) -> ClickTable {
        let new = |a| if a == ClickAction::Settings { ClickAction::QuickPanel } else { a };
        ClickTable(self.0.map(|row| row.map(new)))
    }

    pub fn cell(&self, c: Click, col: Column) -> ClickAction {
        self.0[c as usize][col as usize]
    }

    /// A click without an action still ends the alert.
    pub fn get(&self, c: Click, s: State) -> ClickAction {
        match self.cell(c, s.into()) {
            ClickAction::NoAction if s == State::TimeUp => ClickAction::Stop,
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

    pub fn upgrade(&mut self) {
        for t in [&mut self.all, &mut self.timer, &mut self.stopwatch] {
            *t = t.upgraded();
        }
    }

    pub fn rename(&mut self) {
        for t in [&mut self.all, &mut self.timer, &mut self.stopwatch] {
            *t = t.renamed();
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
    match a {
        ClickAction::Start | ClickAction::Resume => HoverIcon::Play,
        ClickAction::Restart => HoverIcon::Restart,
        ClickAction::Pause => HoverIcon::Pause,
        ClickAction::Stop => HoverIcon::Stop,
        ClickAction::SwitchShape => HoverIcon::Shape,
        ClickAction::QuickPanel | ClickAction::Settings => HoverIcon::Gear,
        ClickAction::NoAction if c == Click::Ctrl && s == State::Ready => HoverIcon::GreyStop,
        ClickAction::NoAction => HoverIcon::GreyDot,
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
            (Click::Plain, [A::Pause, A::Resume, A::Start]),
            (Click::Shift, [A::Restart, A::Restart, A::NoAction]),
            (Click::Ctrl, [A::Stop, A::Stop, A::NoAction]),
            (Click::CtrlShift, [A::QuickPanel, A::QuickPanel, A::QuickPanel]),
        ] {
            let got = [S::Running, S::Paused, S::Ready].map(|s| t.get(click, s));
            assert_eq!(got, want, "{click:?}");
            let time_up = if want[2] == A::NoAction { A::Stop } else { want[2] };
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
        assert_eq!(hover_icon(A::NoAction, Click::Shift, S::Ready), HoverIcon::GreyDot);
        assert_eq!(hover_icon(A::NoAction, Click::Ctrl, S::Ready), HoverIcon::GreyStop);
        assert_eq!(hover_icon(A::NoAction, Click::Plain, S::Ready), HoverIcon::GreyDot);
        assert_eq!(hover_icon(A::NoAction, Click::Shift, S::Running), HoverIcon::GreyDot);
        assert_eq!(hover_icon(A::Start, Click::Plain, S::Ready), HoverIcon::Play);
        assert_eq!(hover_icon(A::Resume, Click::Plain, S::Paused), HoverIcon::Play);
        assert_eq!(hover_icon(A::Pause, Click::Shift, S::Running), HoverIcon::Pause);
        assert_eq!(hover_icon(A::Stop, Click::Ctrl, S::TimeUp), HoverIcon::Stop);
    }

    #[test]
    fn any_click_without_an_action_ends_the_alert_and_a_chosen_one_wins() {
        let mut t = ClickTable::default();
        for c in Click::ALL {
            t.set(c, Column::Ready, A::NoAction);
            assert_eq!((t.get(c, S::TimeUp), t.get(c, S::Ready)), (A::Stop, A::NoAction));
        }
        t.set(Click::Ctrl, Column::Ready, A::Start);
        assert_eq!(t.get(Click::Ctrl, S::TimeUp), A::Start);
    }

    #[test]
    fn row_reset() {
        let mut t = ClickTable::default();
        t.set(Click::Plain, Column::Running, A::Restart);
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
        c.table_mut(Mode::Stopwatch).set(Click::Plain, Column::Ready, A::Settings);
        assert_eq!(c.table(Mode::Timer).cell(Click::Plain, Column::Ready), A::Settings);
        c.use_per_mode();
        c.table_mut(Mode::Stopwatch).set(Click::Plain, Column::Ready, A::SwitchShape);
        assert_eq!(c.table(Mode::Timer).cell(Click::Plain, Column::Ready), A::Settings);
        assert_eq!(c.table(Mode::Stopwatch).cell(Click::Plain, Column::Ready), A::SwitchShape);
    }

    #[test]
    fn only_what_makes_sense_can_be_chosen_and_every_default_is_among_it() {
        for col in Column::ALL {
            let names: std::collections::BTreeSet<_> = col.actions().iter().map(|a| a.name()).collect();
            assert_eq!(names.len(), col.actions().len(), "each has its own name");
            assert!([A::SwitchShape, A::QuickPanel, A::Settings, A::NoAction].iter().all(|a| col.actions().contains(a)));
            for c in Click::ALL {
                assert!(col.actions().contains(&ClickTable::DEFAULT.cell(c, col)), "{c:?} {col:?}");
            }
        }
        assert!(!Column::Ready.actions().contains(&A::Stop) && !Column::Running.actions().contains(&A::Start));
    }

    #[test]
    fn old_tables_keep_what_was_chosen_and_lose_what_makes_no_sense() {
        assert_eq!(ClickTable::FIRST.upgraded(), ClickTable::DEFAULT);
        assert_eq!(ClickTable::DEFAULT.upgraded(), ClickTable::DEFAULT);
        let every = [A::Start, A::Resume, A::Pause, A::Restart, A::Stop, A::SwitchShape, A::QuickPanel, A::Settings, A::NoAction];
        for a in every {
            let mut t = ClickTable::FIRST;
            for col in Column::ALL {
                t.set(Click::Shift, col, a);
            }
            let new = t.upgraded();
            for col in Column::ALL {
                let got = new.cell(Click::Shift, col);
                assert!(col.actions().contains(&got));
                assert!(got == a || !col.actions().contains(&a), "{a:?} was fine");
            }
            assert_eq!(new.cell(Click::Plain, Column::Running), A::Restart, "the rest of a changed table stays");
        }
        let mut t = ClickTable::FIRST;
        t.set(Click::Shift, Column::Paused, A::Start);
        t.set(Click::Shift, Column::Ready, A::Restart);
        let new = t.upgraded();
        assert_eq!((new.cell(Click::Shift, Column::Paused), new.cell(Click::Shift, Column::Ready)), (A::Resume, A::Start));
    }

    #[test]
    fn no_action_has_a_name() {
        assert_eq!(ClickAction::NoAction.name(), "No action");
    }
}
