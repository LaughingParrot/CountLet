//! Asks a window which points of its title bar are free, as Windows does before a title bar is dragged. The answer is a
//! number for each point: content, empty bar or button. Nothing of what is drawn or written there is seen.

use super::{
    bars::{buttons, hidden_rows},
    screens::scale_at,
    window::frame,
};
use countlet_core::{
    gaps::{free_from_answers, last_free_row, Answer, Asked},
    geometry::Rect,
};
use std::time::{Duration, Instant};
use windows::Win32::{
    Foundation::{GetLastError, SetLastError, ERROR_ACCESS_DENIED, ERROR_SUCCESS, HWND, LPARAM, POINT, WPARAM},
    Graphics::Gdi::ScreenToClient,
    UI::WindowsAndMessaging::*,
};

/// For one point.
const PATIENCE: u32 = 100;
/// For the whole bar. What was not asked by then counts as taken.
const LIMIT: Duration = Duration::from_millis(300);
/// These rows have to be free, from the top of the bar.
const ROWS: [f32; 3] = [15.0, 9.0, 21.0];
/// No title bar is higher.
pub const HIGHEST: f32 = 64.0;
/// Where a window lets itself be dragged everywhere, its bar is as high as most.
const USUAL: f32 = 36.0;
const HIGH: f32 = 60.0;
/// Between two points.
const STEP: f32 = 12.0;
/// Minimise, maximise and close, if Windows does not know where they are.
const BUTTONS: f32 = 140.0;

/// The strip at the top of a window, in pixels of the screen.
pub struct Strip {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    /// Where the window buttons begin, from the left.
    pub end: i32,
    pub scale: f32,
    /// Rows of the window above the screen.
    pub hidden: i32,
    /// The height that the window buttons have.
    pub height: i32,
}

impl Strip {
    pub fn of(window: HWND) -> Option<Strip> {
        let f = frame(window)?;
        let scale = scale_at((f.x + f.w / 2, f.y));
        let hidden = hidden_rows(f);
        let known = buttons(window);
        let end = known.map_or(f.w - (BUTTONS * scale) as i32, |b| b.x).clamp(0, f.w);
        let height = known.map_or(0, |b| b.y + b.h - hidden).clamp((22.0 * scale) as i32, (48.0 * scale) as i32);
        Some(Strip { x: f.x, y: f.y + hidden, width: f.w, end, scale, hidden, height: height.min(f.h - hidden) })
    }
}

fn answer_of(window: HWND, at: POINT) -> Answer {
    const NOTHING_HERE: isize = -1;
    // The part of the window that lies deepest there knows best.
    let mut part = window;
    for _ in 0..16 {
        let mut p = at;
        let inner = unsafe {
            let _ = ScreenToClient(part, &mut p);
            ChildWindowFromPointEx(part, p, CWP_SKIPINVISIBLE | CWP_SKIPDISABLED | CWP_SKIPTRANSPARENT)
        };
        if inner.is_invalid() || inner == part {
            break;
        }
        part = inner;
    }
    match hit(part, at) {
        Ok(NOTHING_HERE) if part != window => hit(window, at).map_or_else(|e| e, meaning),
        Ok(n) => meaning(n),
        Err(e) => e,
    }
}

fn meaning(n: isize) -> Answer {
    if n == HTCAPTION as isize { Answer::Free } else { Answer::Taken }
}

fn hit(window: HWND, at: POINT) -> Result<isize, Answer> {
    let place = (at.y as u32) << 16 | (at.x as u32 & 0xFFFF);
    let mut answer = 0usize;
    unsafe {
        SetLastError(ERROR_SUCCESS);
        let done = SendMessageTimeoutW(window, WM_NCHITTEST, WPARAM(0), LPARAM(place as i32 as isize), SMTO_ABORTIFHUNG, PATIENCE, Some(&mut answer));
        if done.0 == 0 {
            return Err(if GetLastError() == ERROR_ACCESS_DENIED { Answer::Blocked } else { Answer::Silent });
        }
    }
    Ok(answer as i32 as isize)
}

/// One column of the strip: free if every row is.
fn column(window: HWND, s: &Strip, x: i32) -> Answer {
    for row in ROWS {
        let answer = answer_of(window, POINT { x: s.x + x, y: s.y + (row * s.scale) as i32 });
        if answer != Answer::Free {
            return answer;
        }
    }
    Answer::Free
}

/// The free parts of the title bar, and its height.
pub fn free(window: HWND, s: &Strip) -> (Asked, i32) {
    let start = Instant::now();
    let found = free_from_answers(s.end, (STEP * s.scale) as i32, |x| column(window, s, x), || start.elapsed() < LIMIT);
    let Asked::Free(parts) = &found else { return (found, s.height) };
    let middle = parts.last().map_or(0, |(a, b)| (a + b) / 2);
    let px = |v: f32| (v * s.scale) as i32;
    let row_is_free = |y| answer_of(window, POINT { x: s.x + middle, y: s.y + y }) == Answer::Free;
    let height = last_free_row(px(ROWS[2]), px(HIGHEST), row_is_free) + 1;
    (found, if height > px(HIGH) { s.height.max(px(USUAL)) } else { height })
}

/// Whether the place that TickLet has in the bar is still free, in the same rows as when it was found. This is asked again
/// and again, so it is short.
pub fn is_still_free(window: HWND, s: &Strip, place: Rect) -> bool {
    const POINTS: i32 = 5;
    (0..=POINTS).all(|i| column(window, s, place.x - s.x + (place.w - 1) * i / POINTS) == Answer::Free)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use windows::{
        core::w,
        Win32::Foundation::LRESULT,
    };

    /// A window that is never shown. `wait` is how long it takes for each answer.
    unsafe extern "system" fn answers(h: HWND, message: u32, a: WPARAM, b: LPARAM) -> LRESULT {
        if message == WM_NCHITTEST {
            let (x, slow) = (b.0 as i16 as i32, unsafe { GetWindowLongPtrW(h, GWLP_USERDATA) });
            if slow > 0 {
                std::thread::sleep(Duration::from_millis(slow as u64));
            }
            return LRESULT(if (300..600).contains(&x) { HTCLIENT } else { HTCAPTION } as isize);
        }
        unsafe { DefWindowProcW(h, message, a, b) }
    }

    pub fn with_window(slow: isize, look: impl FnOnce(HWND) + Send + 'static) {
        unsafe {
            let class = WNDCLASSW { lpfnWndProc: Some(answers), lpszClassName: w!("CountLetAskTest"), ..Default::default() };
            RegisterClassW(&class);
            let h = CreateWindowExW(WS_EX_TOOLWINDOW, w!("CountLetAskTest"), w!(""), WS_POPUP, 0, 0, 1000, 500, None, None, None, None).unwrap();
            SetWindowLongPtrW(h, GWLP_USERDATA, slow);
            let id = h.0 as isize;
            let other = std::thread::spawn(move || look(HWND(id as *mut _)));
            let mut m = MSG::default();
            while !other.is_finished() {
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&m);
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            other.join().unwrap();
            let _ = DestroyWindow(h);
        }
    }

    const STRIP: Strip = Strip { x: 0, y: 0, width: 1000, end: 860, scale: 1.0, hidden: 0, height: 32 };

    #[test]
    fn a_window_tells_what_is_free() {
        with_window(0, |h| {
            let (Asked::Free(f), height) = free(h, &STRIP) else { panic!() };
            assert_eq!((f.len(), height), (2, 36));
            assert_eq!((f[0].1, f[1]), (300, (600, 860)));
            assert!(is_still_free(h, &STRIP, Rect::new(700, 2, 100, 27)) && !is_still_free(h, &STRIP, Rect::new(550, 2, 100, 27)));
        });
    }

    #[test]
    fn a_window_that_hangs_holds_nothing_up() {
        with_window(1000, |h| {
            let start = Instant::now();
            assert_eq!(free(h, &STRIP).0, Asked::Silent);
            assert!(start.elapsed() < Duration::from_millis(500), "{:?}", start.elapsed());
        });
    }

    #[test]
    fn a_window_that_is_gone_is_silent() {
        assert!(matches!(free(HWND(0x7FFF_FFF0 as *mut _), &STRIP).0, Asked::Silent | Asked::Blocked));
        assert!(Strip::of(HWND::default()).is_none());
    }
}
