//! Finds and shows where the widget would sit if it were dropped now.

use super::{
    room,
    seat::Sitting,
    stage::{right_middle, Stage},
};
use crate::{
    parts::ghost::Ghost,
    win::{bars, input, screens, window},
};
use countlet_core::{finding::Level, gaps::Bar, settings::SnapSettings};
use std::{cell::RefCell, collections::HashMap};
use windows::Win32::Foundation::HWND;

/// How far below the top of a window its title bar can be aimed at.
const NEAR: f32 = 48.0;

/// The key of a program, its bar, and how its free space was found.
type Seen = (String, Bar, Level);

#[derive(Default)]
pub struct Aim {
    /// What is known about the bars under the current drag. Nothing yet means that it was asked.
    seen: RefCell<HashMap<isize, Option<Seen>>>,
    target: RefCell<Option<Sitting>>,
    pub ghost: Ghost,
}

impl Aim {
    pub fn start(&self) {
        self.seen.borrow_mut().clear();
    }

    pub fn learn(&self, window: isize, bar: Option<Seen>) {
        self.seen.borrow_mut().insert(window, bar);
    }

    /// Gives a window whose bar has to be read first.
    pub fn look(&self, stage: &Stage, s: &SnapSettings) -> Option<isize> {
        let under = bar_under(stage, s);
        let known = under.and_then(|(h, taskbar)| Some((h, taskbar, self.seen.borrow().get(&(h.0 as isize)).cloned()?)));
        let target = known.and_then(|(h, taskbar, bar)| landing(stage, h, taskbar, bar.filter(|(app, ..)| taskbar || !s.is_excepted(app))?));
        let spot = target.as_ref().and_then(|t| stage.rect_of(t));
        self.target.replace(target.filter(|_| spot.is_some()));
        let id = under?.0 .0 as isize;
        if self.seen.borrow().contains_key(&id) {
            return None;
        }
        self.learn(id, None);
        Some(id)
    }

    /// The bar of this window was read, and it has no room there.
    pub fn is_full(&self, window: isize, s: &SnapSettings) -> bool {
        let seen = self.seen.borrow();
        let has_bar = matches!(seen.get(&window), Some(Some((app, ..))) if !s.is_excepted(app));
        has_bar && self.target.borrow().is_none()
    }

    /// Nothing is under it that it could sit in.
    pub fn rest(&self) {
        self.target.take();
    }

    /// Where it would sit now.
    pub fn target(&self) -> Option<Sitting> {
        self.target.borrow().clone()
    }

    /// The widget was let go. Gives where it sits from now on, unless it floats.
    pub fn finish(&self) -> Option<Sitting> {
        self.ghost.hide();
        self.seen.borrow_mut().clear();
        self.target.take()
    }
}

/// The window or taskbar whose bar the widget is held over, and whether it is a taskbar.
pub fn bar_under(stage: &Stage, s: &SnapSettings) -> Option<(HWND, bool)> {
    let mouse = input::cursor();
    let under = |h: &HWND| s.taskbar && window::bounds(*h).is_some_and(|b| b.contains(mouse, 0));
    if let Some(h) = bars::taskbars().into_iter().find(under) {
        return Some((h, true));
    }
    let r = stage.body.shape();
    let (right, middle) = right_middle(r);
    let point = (right - r.w / 2, middle);
    // The user sees the settings there, not what is behind them.
    if stage.settings_window().is_some_and(|h| bars::is_seen_at(h, point)) {
        return None;
    }
    let h = bars::window_at(point).filter(|_| s.title_bar)?;
    let f = window::frame(h)?;
    let top = f.y.max(screens::screen_at((f.x + f.w / 2, f.y + f.h / 2)).map_or(f.y, |s| s.all.y));
    (middle - top < stage.body.px(NEAR)).then_some((h, false))
}

/// Where it would sit in this bar, as close as possible to where it is now.
pub fn landing(stage: &Stage, h: HWND, taskbar: bool, (app, bar, by): Seen) -> Option<Sitting> {
    let f = if taskbar { window::bounds(h) } else { window::frame(h) }?;
    let right = room::same_middle(stage, &bar);
    let (spot, size) = room::find(stage, &bar, None, Some(right - f.x))?;
    Some(Sitting { window: h.0 as isize, taskbar, app, off: bar.width - spot.right, bar, disc: spot.disc, size, by, loose: false })
}
