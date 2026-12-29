//! Where TickLet sits, and how it stays out of the way.

use super::MAX_PLACE;
use crate::finding::{Finding, Level};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const MOST_SPOTS: usize = 200;

/// Where the user last put the widget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Place {
    Free,
    TitleBar,
    Taskbar,
}

/// What the user has chosen for one app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// As for all apps.
    Automatic,
    Way(Level),
    /// TickLet does not snap there.
    Off,
}

impl Choice {
    /// In the order of the list in the settings.
    pub const ALL: [Choice; 6] =
        [Choice::Automatic, Choice::Way(Level::Ask), Choice::Way(Level::Positions), Choice::Way(Level::Picture), Choice::Way(Level::Hand), Choice::Off];
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SnapSettings {
    pub title_bar: bool,
    pub follow: bool,
    pub taskbar: bool,
    pub place: Place,
    /// The chosen spot for each program: its key, and the distance from the right end of the bar.
    pub spots: BTreeMap<String, i32>,
    /// Where on the screens the taskbar is that was chosen. Every screen can have one.
    pub taskbar_at: Option<(i32, i32)>,
    /// Programs in whose title bars it does not sit.
    pub kept_out: BTreeSet<String>,
    /// How CountLet may look for free space.
    pub finding: Finding,
    /// The way that was found to be right for a program, by its key.
    pub levels: BTreeMap<String, Level>,
    /// The answer to the question whether it may look at a picture.
    pub pictures: Option<bool>,
    pub remember_places: bool,
}

/// Names a program without telling where it is: `chrome.exe#1f3a9c02`. Two programs can have the same file name, and
/// the folder could contain the name of the user. Numbers in it are left out, because they change with an update.
pub fn app_key(path: &str) -> String {
    let path = path.to_lowercase();
    let (folder, file) = path.rsplit_once('\\').unwrap_or(("", &path));
    let sum = folder.bytes().filter(|b| !b.is_ascii_digit() && *b != b'.').fold(0x811C_9DC5_u32, |sum, b| (sum ^ u32::from(b)).wrapping_mul(0x0100_0193));
    if folder.is_empty() { file.to_owned() } else { format!("{file}#{sum:08x}") }
}

/// What is kept for a program by its key, or for every one with its file name.
pub fn kept_for<T: Copy>(all: &BTreeMap<String, T>, app: &str) -> Option<T> {
    let app = app.to_lowercase();
    all.get(&app).or_else(|| all.get(file_of(&app))).copied()
}

/// The file name in a key.
pub fn file_of(key: &str) -> &str {
    key.split_once('#').map_or(key, |(file, _)| file)
}

impl Default for SnapSettings {
    fn default() -> Self {
        SnapSettings {
            title_bar: true,
            follow: true,
            taskbar: true,
            place: Place::TitleBar,
            spots: BTreeMap::new(),
            taskbar_at: None,
            kept_out: BTreeSet::new(),
            finding: Finding::default(),
            levels: BTreeMap::new(),
            pictures: None,
            remember_places: true,
        }
    }
}

impl SnapSettings {
    /// Stands for the taskbar among the programs. No file can have this name.
    pub const TASKBAR: &str = "<taskbar>";

    pub fn remember(&mut self, app: &str, spot: i32) {
        // By hand, nobody but the user knows the place.
        if self.remember_places || self.level(app) == Some(Level::Hand) {
            remember(&mut self.spots, app, spot);
        }
    }

    /// Earlier versions knew programs only by their file name.
    pub fn spot(&self, app: &str) -> Option<i32> {
        kept_for(&self.spots, app)
    }

    pub fn forget_spot(&mut self, app: &str) {
        let app = app.to_lowercase();
        self.spots.remove(file_of(&app));
        self.spots.remove(&app);
    }

    pub fn set_remember_places(&mut self, on: bool) {
        self.remember_places = on;
        if !on {
            let levels = &self.levels;
            self.spots.retain(|app, _| kept_for(levels, app) == Some(Level::Hand));
        }
    }

    pub fn level(&self, app: &str) -> Option<Level> {
        kept_for(&self.levels, app)
    }

    pub fn set_level(&mut self, app: &str, level: Level) {
        if !app.is_empty() {
            self.forget_level(app);
            remember(&mut self.levels, app, level);
        }
    }

    fn forget_level(&mut self, app: &str) {
        let app = app.to_lowercase();
        self.levels.remove(file_of(&app));
        self.levels.remove(&app);
    }

    pub fn choice(&self, app: &str) -> Choice {
        if self.is_excepted(app) {
            return Choice::Off;
        }
        self.level(app).map_or(Choice::Automatic, Choice::Way)
    }

    /// Off keeps the rest, so that it is there again afterwards.
    pub fn choose(&mut self, app: &str, choice: Choice) {
        self.except(app, choice == Choice::Off);
        match choice {
            Choice::Automatic => self.forget_level(app),
            Choice::Way(l) => self.set_level(app, l),
            Choice::Off => {}
        }
        if !self.remember_places && self.level(app) != Some(Level::Hand) {
            self.forget_spot(app);
        }
    }

    /// As if this program had never been seen.
    pub fn start_again(&mut self, app: &str) {
        self.forget_spot(app);
        self.forget_level(app);
        self.except(app, false);
    }

    /// Every program about which something is remembered.
    pub fn known(&self) -> BTreeSet<&str> {
        let named = self.spots.keys().chain(self.levels.keys()).chain(&self.kept_out).map(String::as_str);
        let (mut all, files): (BTreeSet<&str>, BTreeSet<&str>) = named.filter(|k| *k != SnapSettings::TASKBAR).partition(|k| k.contains('#'));
        // One that is known only by its file name is the same app.
        let alone: Vec<&str> = files.into_iter().filter(|f| !all.iter().any(|k| file_of(k) == *f)).collect();
        all.extend(alone);
        all
    }

    /// The key under which this app is listed. One that was known only by its file name can be known better by now.
    pub fn listed_as(&self, key: &str) -> String {
        let better = |k: &&str| k.contains('#') && file_of(k) == key;
        if key.contains('#') { key.to_owned() } else { self.known().into_iter().find(better).unwrap_or(key).to_owned() }
    }

    /// The user does not want it in the title bar of this program.
    pub fn is_excepted(&self, app: &str) -> bool {
        self.kept_out.contains(file_of(&app.to_lowercase()))
    }

    pub fn except(&mut self, app: &str, on: bool) {
        let app = file_of(&app.to_lowercase()).to_owned();
        if on && self.kept_out.len() < MOST_SPOTS {
            self.kept_out.insert(app);
        } else {
            self.kept_out.remove(&app);
        }
    }

    pub(super) fn repair(&mut self) {
        self.spots.retain(|app, spot| !app.is_empty() && (0..=MAX_PLACE).contains(spot));
        forget_most(&mut self.spots);
        self.levels.retain(|app, _| !app.is_empty());
        forget_most(&mut self.levels);
        self.taskbar_at = self.taskbar_at.filter(|(x, y)| [x, y].iter().all(|n| (-MAX_PLACE..=MAX_PLACE).contains(*n)));
        let possible = match self.place {
            Place::Free => true,
            Place::TitleBar => self.title_bar,
            Place::Taskbar => self.taskbar,
        };
        if !possible {
            self.place = Place::Free;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WhenFloating {
    Fade,
    FadeAndMove,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WhenFull {
    Faint,
    Notify,
    /// As everywhere else.
    Normal,
}

/// Staying out of the way.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AwaySettings {
    pub on: bool,
    pub floating: WhenFloating,
    /// The ways it moves, tried in this order: up into the title bar, beside the window, into the farthest corner.
    pub to_title_bar: bool,
    pub to_side: bool,
    pub to_corner: bool,
    pub full: WhenFull,
    /// The question about full screen is asked only once.
    pub asked: bool,
    /// Where the widget sits over each full-screen program: the distance of its right edge and its top
    /// from the top right corner of the screen.
    pub spots: BTreeMap<String, (i32, i32)>,
}

impl Default for AwaySettings {
    fn default() -> Self {
        AwaySettings {
            on: true,
            floating: WhenFloating::Fade,
            to_title_bar: true,
            to_side: true,
            to_corner: true,
            full: WhenFull::Faint,
            asked: false,
            spots: BTreeMap::new(),
        }
    }
}

impl AwaySettings {
    /// Whether something happens in full screen. This does not depend on `on`, which is about work beside the widget.
    pub fn minds_full_screen(&self) -> bool {
        self.full != WhenFull::Normal
    }

    pub fn is_active(&self) -> bool {
        self.on || self.minds_full_screen()
    }

    pub fn remember(&mut self, app: &str, spot: (i32, i32)) {
        remember(&mut self.spots, app, spot);
    }

    pub fn spot(&self, app: &str) -> Option<(i32, i32)> {
        self.spots.get(&app.to_lowercase()).copied()
    }

    /// Full screen knows an app only by its file name.
    pub fn forget(&mut self, app: &str) {
        self.spots.remove(file_of(&app.to_lowercase()));
    }

    pub(super) fn repair(&mut self) {
        let far = 0..=MAX_PLACE;
        self.spots.retain(|app, (x, y)| !app.is_empty() && far.contains(x) && far.contains(y));
        forget_most(&mut self.spots);
    }
}

/// Keeps the chosen spot of a program, however its name is written.
fn remember<T>(spots: &mut BTreeMap<String, T>, app: &str, spot: T) {
    let app = app.to_lowercase();
    if spots.len() >= MOST_SPOTS && !spots.contains_key(&app) {
        spots.pop_first();
    }
    spots.insert(app, spot);
}

fn forget_most<T>(spots: &mut BTreeMap<String, T>) {
    while spots.len() > MOST_SPOTS {
        spots.pop_first();
    }
}
