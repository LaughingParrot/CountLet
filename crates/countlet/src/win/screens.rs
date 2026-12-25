//! The screens: where they are, how large things are on them, and what of them is free.

use countlet_core::geometry::Rect;
use windows::Win32::{Foundation::*, Graphics::Gdi::*, UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI}};

/// One screen: all of it, and its usable area without taskbars.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Screen {
    pub all: Rect,
    pub work: Rect,
    main: bool,
}

impl Screen {
    #[cfg(test)]
    pub fn new(all: Rect, work: Rect, main: bool) -> Screen {
        Screen { all, work, main }
    }
}

pub(super) fn from_rect(r: RECT) -> Rect {
    Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top)
}

fn screen(m: HMONITOR) -> Option<Screen> {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let known = unsafe { GetMonitorInfoW(m, &mut info) }.as_bool();
    known.then(|| Screen {
        all: from_rect(info.rcMonitor),
        work: from_rect(info.rcWork),
        main: info.dwFlags & 1 != 0,
    })
}

/// The screen that holds a point, or the closest one.
pub fn screen_at((x, y): (i32, i32)) -> Option<Screen> {
    pretend!(|d| d.screen_at((x, y)));
    screen(unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) })
}

/// The main screen comes first.
pub fn screens() -> Vec<Screen> {
    pretend!(|d| d.screens.borrow().clone());
    unsafe extern "system" fn add(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> windows::core::BOOL {
        let out = unsafe { &mut *(out.0 as *mut Vec<Screen>) };
        out.extend(screen(m));
        true.into()
    }
    let mut found: Vec<Screen> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(add), LPARAM(&raw mut found as isize));
    }
    found.sort_by_key(|s| !s.main);
    found
}

/// Usable screen areas without taskbars, the main screen first.
pub fn work_areas() -> Vec<Rect> {
    screens().into_iter().map(|s| s.work).collect()
}

/// Display scale of the screen that holds a point.
pub fn scale_at((x, y): (i32, i32)) -> f32 {
    pretend!(|d| d.scale_at((x, y)));
    let (mut dx, mut dy) = (96, 96);
    let _ = unsafe {
        let screen = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        GetDpiForMonitor(screen, MDT_EFFECTIVE_DPI, &mut dx, &mut dy)
    };
    dx as f32 / 96.0
}

/// Display scale of the main screen, which always holds the point (0, 0).
pub fn main_scale() -> f32 {
    scale_at((0, 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_main_screen_comes_first() {
        let areas = work_areas();
        assert!(areas.iter().all(|a| a.w > 0 && a.h > 0));
        // The main screen holds (0, 0); a taskbar at the top or left can push its free area a little.
        assert!(areas[0].contains((0, 0), 200), "{areas:?}");
        assert!((1.0..=5.0).contains(&main_scale()));
    }
}
