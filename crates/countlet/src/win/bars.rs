//! Reads the title bars of other apps, and the taskbar. A thread does it, so a slow app never holds up CountLet.

use super::{
    hub::{tell, News},
    program::{behind, owner, Seen},
    screens::{scale_at, screen_at},
    window::{bounds, frame},
};
use crate::diag;
use countlet_core::{
    gaps::{self, Bar},
    geometry::Rect,
    health::Problem,
    settings::SnapSettings,
};
use std::{
    ffi::c_void,
    sync::mpsc::{channel, Receiver, Sender},
    time::{Duration, Instant},
};
use windows::{
    core::{w, BOOL, PCWSTR},
    Win32::{
        Foundation::{HWND, LPARAM, RECT},
        Graphics::{Dwm::*, Gdi::*},
        Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS},
        System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED},
        UI::{Accessibility::*, WindowsAndMessaging::*},
    },
};

/// A thread that has not answered for this long is left behind, and the next question gets a new one.
const TOO_LONG: Duration = Duration::from_millis(1500);
/// Threads that may be left behind before CountLet stops asking for a while.
const MOST_LOST: u8 = 4;
/// Narrower windows are dialogs and tools.
const LEAST_WIDTH: f32 = 360.0;
/// Larger pictures are not worth it, and no screen is this wide.
const MOST_WIDTH: i32 = 16_384;

/// What was found out about a window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub ticket: u64,
    pub window: isize,
    pub app: String,
    pub bar: Look,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Look {
    Bar(Bar),
    /// It looks as it did the last time.
    Same,
    /// There is no bar, or it cannot be understood.
    Unknown,
}

struct Question {
    ticket: u64,
    window: isize,
    /// Only look closely if the screen changed outside this part, which CountLet itself covers.
    unless_same: Option<Rect>,
}

struct Running {
    ask: Sender<Question>,
    /// When the oldest question without an answer was asked.
    waiting: Option<Instant>,
}

#[derive(Default)]
pub struct Reader {
    running: Option<Running>,
    ticket: u64,
    lost: u8,
}

impl Reader {
    /// The answer comes as news with the number that is returned here.
    pub fn ask(&mut self, window: isize, unless_same: Option<Rect>) -> u64 {
        pretend!(|d| {
            self.ticket += 1;
            let taskbar = window == d.bar.0 as isize;
            let title = || d.other.borrow().as_ref().and_then(|o| o.bar.clone());
            let bar = if taskbar { d.taskbar.borrow().clone() } else { title() }.map_or(Look::Unknown, Look::Bar);
            let app = match (taskbar, &bar) {
                (true, _) => SnapSettings::TASKBAR.into(),
                (_, Look::Unknown) => String::new(),
                _ => super::pretend::EDITOR.into(),
            };
            tell(News::Bar(Found { ticket: self.ticket, window, app, bar }));
            self.ticket
        });
        if self.running.as_ref().is_some_and(|r| r.waiting.is_some_and(|t| t.elapsed() > TOO_LONG)) {
            if self.lost >= MOST_LOST {
                // The last question still counts, so its answer starts everything again.
                return self.ticket;
            }
            self.lost += 1;
            self.running = None;
        }
        self.ticket += 1;
        if self.running.is_none() {
            self.running = start();
        }
        if let Some(r) = &mut self.running {
            let q = Question { ticket: self.ticket, window, unless_same };
            if r.ask.send(q).is_ok() {
                r.waiting.get_or_insert_with(Instant::now);
            } else {
                self.running = None;
            }
        }
        self.ticket
    }

    pub fn answered(&mut self, ticket: u64) {
        if ticket == self.ticket {
            self.lost = 0;
            if let Some(r) = &mut self.running {
                r.waiting = None;
            }
        }
    }

    /// Ends the thread.
    pub fn stop(&mut self) {
        self.running = None;
    }
}

fn start() -> Option<Running> {
    let (ask, questions) = channel();
    let thread = std::thread::Builder::new().name("bars".into()).spawn(move || work(&questions));
    diag::check(Problem::SnapStart, thread)?;
    Some(Running { ask, waiting: None })
}

fn work(questions: &Receiver<Question>) {
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    let mut automation = None;
    // The window looked at last, and how its bar looked on the screen.
    let mut last = (0, 0);
    while let Ok(mut q) = questions.recv() {
        // Only the latest question matters.
        while let Ok(newer) = questions.try_recv() {
            q = newer;
        }
        let window = HWND(q.window as *mut c_void);
        let taskbar = is_taskbar(window);
        let look = match q.unless_same.map(|cover| (q.window, sum_of_strip(window, cover))) {
            Some(now) if now == last => Look::Same,
            now => {
                last = now.unwrap_or((0, 0));
                let bar = if taskbar { read_taskbar(window, &mut automation) } else { read_title(window) };
                bar.map_or(Look::Unknown, Look::Bar)
            }
        };
        let app = match (&look, taskbar) {
            (_, true) => SnapSettings::TASKBAR.into(),
            (Look::Bar(_), _) => match behind(window) {
                Seen::App(p) => p.exe,
                _ => String::new(),
            },
            _ => String::new(),
        };
        tell(News::Bar(Found { ticket: q.ticket, window: q.window, app, bar: look }));
    }
    drop(automation);
    if com {
        unsafe { CoUninitialize() };
    }
}

// ---- Which windows ----

fn class_is(window: HWND, names: &[&str]) -> bool {
    let mut text = [0u16; 64];
    let len = unsafe { GetClassNameW(window, &mut text) }.max(0) as usize;
    let name = String::from_utf16_lossy(text.get(..len).unwrap_or_default());
    names.contains(&name.as_str())
}

pub fn is_taskbar(window: HWND) -> bool {
    pretend!(|d| window == d.bar);
    class_is(window, &["Shell_TrayWnd", "Shell_SecondaryTrayWnd"])
}

/// The taskbars of all screens, the main one first.
pub fn taskbars() -> Vec<HWND> {
    pretend!(|d| d.taskbar.borrow().iter().map(|_| d.bar).collect());
    let mut found = Vec::new();
    for name in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
        let mut after = None;
        while let Ok(h) = unsafe { FindWindowExW(None, after, name, PCWSTR::null()) } {
            // Another program could use this name too, and some do.
            if unsafe { IsWindowVisible(h) }.as_bool() && found.len() < 16 {
                found.push(h);
            }
            after = Some(h);
        }
    }
    found
}

fn style(window: HWND, which: WINDOW_LONG_PTR_INDEX) -> u32 {
    unsafe { GetWindowLongPtrW(window, which) as u32 }
}

pub fn is_cloaked(window: HWND) -> bool {
    let mut cloaked = 0u32;
    let size = size_of_val(&cloaked) as u32;
    let _ = unsafe { DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&raw mut cloaked).cast(), size) };
    cloaked != 0
}

/// An ordinary window of another app, large enough to have free space in its title bar.
pub fn is_suitable(window: HWND) -> bool {
    pretend!(|d| d.is_other(window) && d.is_open(window));
    unsafe {
        if !IsWindowVisible(window).as_bool() || IsIconic(window).as_bool() || is_cloaked(window) {
            return false;
        }
        let owned = GetWindow(window, GW_OWNER).is_ok_and(|o| !o.is_invalid());
        let plain = style(window, GWL_EXSTYLE) & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE).0 == 0;
        if style(window, GWL_STYLE) & WS_CAPTION.0 != WS_CAPTION.0 || owned || !plain {
            return false;
        }
    }
    let Some(f) = frame(window) else { return false };
    owner(window).is_some_and(|pid| pid != std::process::id())
        && f.w as f32 >= LEAST_WIDTH * scale_at((f.x + f.w / 2, f.y))
}

/// A window of another program that can be seen. In full screen it may have lost its title bar and still draw one.
pub fn is_open_app(window: HWND) -> bool {
    pretend!(|d| d.is_other(window) && d.is_open(window));
    let seen = unsafe { IsWindowVisible(window).as_bool() && !IsIconic(window).as_bool() } && !is_cloaked(window);
    seen && owner(window).is_some_and(|pid| pid != std::process::id())
}

pub fn is_whole_screen(f: Rect) -> bool {
    screen_at((f.x + f.w / 2, f.y + f.h / 2)).is_some_and(|s| f == s.all)
}

/// All top windows, the front one first.
fn each_window(mut stop_at: impl FnMut(HWND) -> bool) -> Option<HWND> {
    unsafe extern "system" fn each(h: HWND, state: LPARAM) -> BOOL {
        let (check, found) = unsafe { &mut *(state.0 as *mut (&mut dyn FnMut(HWND) -> bool, Option<HWND>)) };
        if check(h) {
            *found = Some(h);
        }
        found.is_none().into()
    }
    let mut state: (&mut dyn FnMut(HWND) -> bool, Option<HWND>) = (&mut stop_at, None);
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut state as isize)) };
    state.1
}

/// The suitable window closest to the front.
pub fn top_window() -> Option<HWND> {
    pretend!(|d| d.front());
    each_window(is_suitable)
}

/// The window the user sees at a point, without CountLet's own, if it is suitable.
pub fn window_at(point: (i32, i32)) -> Option<HWND> {
    pretend!(|d| d.front().filter(|h| d.frame(*h).is_some_and(|f| f.contains(point, 0))));
    each_window(|h| {
        let seen = unsafe { IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() } && !is_cloaked(h);
        let passes = style(h, GWL_EXSTYLE) & WS_EX_TRANSPARENT.0 != 0;
        seen && !passes && owner(h) != Some(std::process::id()) && frame(h).is_some_and(|f| f.contains(point, 0))
    })
    .filter(|h| is_suitable(*h))
}

/// The full-screen app on this screen, such as a video, a game or a presentation.
/// A maximised window is not one, even when the taskbar hides by itself.
pub fn fills(screen: Rect) -> Option<HWND> {
    pretend!(|d| d.fills(screen));
    let middle = (screen.x + screen.w / 2, screen.y + screen.h / 2);
    let top = each_window(|h| {
        let seen = unsafe { IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() };
        // Overlays of other tools lie above everything, too.
        let overlay = style(h, GWL_EXSTYLE) & (WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW).0 != 0;
        let ours = owner(h) == Some(std::process::id());
        seen && !overlay && !ours && !is_cloaked(h) && frame(h).is_some_and(|f| f.contains(middle, 0))
    })?;
    let f = frame(top)?;
    let whole = f.x <= screen.x && f.y <= screen.y && f.x + f.w >= screen.x + screen.w && f.y + f.h >= screen.y + screen.h;
    let titled = style(top, GWL_STYLE) & WS_CAPTION.0 == WS_CAPTION.0 && unsafe { IsZoomed(top) }.as_bool();
    (whole && !titled && !class_is(top, &["Progman", "WorkerW"])).then_some(top)
}

// ---- Title bars ----

/// A picture in memory, in rows of 0x00RRGGBB.
struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
    bits: *const u32,
    w: i32,
    h: i32,
}

impl Canvas {
    fn new(w: i32, h: i32) -> Option<Canvas> {
        if !(1..=MOST_WIDTH).contains(&w) || !(1..=2000).contains(&h) {
            return None;
        }
        let header = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        };
        let info = BITMAPINFO { bmiHeader: header, ..Default::default() };
        unsafe {
            let dc = CreateCompatibleDC(None);
            let mut bits = std::ptr::null_mut::<c_void>();
            let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
                let _ = DeleteDC(dc);
                return None;
            };
            let before = SelectObject(dc, bitmap.into());
            Some(Canvas { dc, bitmap, before, bits: bits as *const u32, w, h })
        }
    }

    /// Whole rows from `y` on, and only `width` columns from `x` on.
    fn part(&self, x: i32, y: i32, width: i32) -> Vec<u32> {
        let _ = unsafe { GdiFlush() };
        let all = unsafe { std::slice::from_raw_parts(self.bits, (self.w * self.h) as usize) };
        let columns = x.clamp(0, self.w) as usize..(x + width).clamp(0, self.w) as usize;
        let rows = all.chunks_exact(self.w as usize).skip(y.max(0) as usize);
        rows.flat_map(|row| &row[columns.clone()]).map(|p| p & 0xFF_FFFF).collect()
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.before);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

/// Distance from the top of the window to the first row that is on the screen. A maximised window reaches past it.
fn hidden_rows(f: Rect) -> i32 {
    screen_at((f.x + f.w / 2, f.y + f.h / 2)).map_or(0, |s| (s.all.y - f.y).max(0))
}

/// Looks only at the thin strip at the top of the window, which is forgotten at once.
fn read_title(window: HWND) -> Option<Bar> {
    const DRAWN_BY_WINDOWS: u32 = 2;
    if unsafe { IsHungAppWindow(window) }.as_bool() {
        return None;
    }
    let (whole, f) = (bounds(window)?, frame(window)?);
    if !is_suitable(window) && !(is_open_app(window) && is_whole_screen(f)) {
        return None;
    }
    let scale = scale_at((f.x + f.w / 2, f.y));
    let hidden = hidden_rows(f);
    let first = f.y - whole.y + hidden;
    let strip = ((64.0 * scale) as i32).min(f.h - hidden);
    let canvas = Canvas::new(whole.w, first + strip)?;
    if !unsafe { PrintWindow(window, canvas.dc, PRINT_WINDOW_FLAGS(DRAWN_BY_WINDOWS)) }.as_bool() {
        return None;
    }
    let pixels = canvas.part(f.x - whole.x, first, f.w);
    let bar = gaps::title_bar(&pixels, f.w as usize, scale, buttons(window))?;
    Some(Bar { top: hidden, ..bar })
}

/// What a part of the screen shows now, a few times smaller.
pub fn picture_of(area: Rect, smaller: i32) -> Option<(Vec<u32>, usize)> {
    let (w, h) = (area.w / smaller, area.h / smaller);
    let canvas = Canvas::new(w, h)?;
    unsafe {
        let screen = GetDC(None);
        SetStretchBltMode(canvas.dc, COLORONCOLOR);
        let drawn = StretchBlt(canvas.dc, 0, 0, w, h, Some(screen), area.x, area.y, w * smaller, h * smaller, SRCCOPY);
        ReleaseDC(None, screen);
        drawn.as_bool().then(|| (canvas.part(0, 0, w), w as usize))
    }
}

/// The height of the window buttons, if Windows draws them.
fn buttons(window: HWND) -> Option<i32> {
    let mut r = RECT::default();
    let size = size_of_val(&r) as u32;
    unsafe { DwmGetWindowAttribute(window, DWMWA_CAPTION_BUTTON_BOUNDS, (&raw mut r).cast(), size) }.ok()?;
    (r.right > r.left).then_some(r.bottom - r.top)
}

/// A number that changes when the bar looks different on the screen.
fn sum_of_strip(window: HWND, cover: Rect) -> u64 {
    let Some(f) = frame(window) else { return 0 };
    let hidden = hidden_rows(f);
    let h = ((48.0 * scale_at((f.x + f.w / 2, f.y))) as i32).min(f.h - hidden);
    let Some(canvas) = Canvas::new(f.w, h) else { return 0 };
    unsafe {
        let screen = GetDC(None);
        let _ = BitBlt(canvas.dc, 0, 0, f.w, h, Some(screen), f.x, f.y + hidden, SRCCOPY);
        ReleaseDC(None, screen);
    }
    let mut sum = 0xCBF2_9CE4_8422_2325_u64 ^ f.w as u64;
    for (i, p) in canvas.part(0, 0, f.w).into_iter().enumerate() {
        let (x, y) = (f.x + i as i32 % f.w, f.y + hidden + i as i32 / f.w);
        if !cover.contains((x, y), 2) {
            sum = (sum ^ u64::from(p)).wrapping_mul(0x100_0000_01B3);
        }
    }
    sum
}

// ---- The taskbar ----

fn read_taskbar(window: HWND, automation: &mut Option<IUIAutomation2>) -> Option<Bar> {
    let f = bounds(window)?;
    let scale = scale_at((f.x + f.w / 2, f.y));
    if f.w < f.h || unsafe { IsHungAppWindow(window) }.as_bool() {
        return None;
    }
    if automation.is_none() {
        *automation = unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }.ok();
        if let Some(a) = automation.as_ref() {
            unsafe {
                let _ = a.SetConnectionTimeout(1000);
                let _ = a.SetTransactionTimeout(1000);
            }
        }
    }
    let taken = items(automation.as_ref()?, window).ok()?;
    if taken.is_empty() {
        return None;
    }
    let mut taken: Vec<(i32, i32)> = taken
        .iter()
        // Containers can be as wide as the whole taskbar, and are empty between their items.
        .filter(|r| r.right > r.left && r.bottom > r.top)
        .map(|r| (r.left - f.x, r.right - f.x))
        .collect();
    // The end of the taskbar shows the desktop when it is clicked.
    taken.push((f.w - (12.0 * scale) as i32, f.w));
    let free = gaps::free_between(f.w, &taken);
    Some(Bar { width: f.w, top: 0, height: f.h, dark: taskbar_is_dark(), free })
}

/// Where the taskbar has something that can be clicked.
fn items(a: &IUIAutomation2, window: HWND) -> windows::core::Result<Vec<RECT>> {
    unsafe {
        let cache = a.CreateCacheRequest()?;
        cache.AddProperty(UIA_BoundingRectanglePropertyId)?;
        cache.SetAutomationElementMode(AutomationElementMode_None)?;
        let focusable = a.CreatePropertyCondition(UIA_ControlTypePropertyId, &UIA_ButtonControlTypeId.0.into())?;
        let bar = a.ElementFromHandle(window)?;
        let found = bar.FindAllBuildCache(TreeScope_Descendants, &focusable, &cache)?;
        (0..found.Length()?.min(500)).map(|i| found.GetElement(i)?.CachedBoundingRectangle()).collect()
    }
}

/// Whether light text is needed on the taskbar.
fn taskbar_is_dark() -> bool {
    !super::theme::taskbar_is_light()
}

/// Whether the taskbar at this place is hidden, or just sliding away.
pub fn is_tucked(f: Rect) -> bool {
    screen_at((f.x + f.w / 2, f.y)).is_some_and(|s| f.y + f.h / 2 >= s.all.y + s.all.h || f.y + f.h / 2 <= s.all.y)
}

/// Whether `own` hides behind `other`.
pub fn is_behind(own: HWND, other: HWND) -> bool {
    let first = each_window(|h| h == own || h == other);
    first == Some(other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_without_a_title_bar_are_left_alone() {
        let desktop = unsafe { GetDesktopWindow() };
        assert!(!is_suitable(desktop) && !is_suitable(HWND::default()));
        for t in taskbars() {
            assert!(is_taskbar(t) && !is_suitable(t));
        }
        assert_eq!(read_title(HWND::default()), None);
        assert_eq!(read_title(desktop), None);
        assert_eq!(read_taskbar(HWND::default(), &mut None), None);
        assert_eq!(sum_of_strip(HWND::default(), Rect::new(0, 0, 0, 0)), 0);
    }

    #[test]
    fn impossible_pictures_are_refused() {
        for (w, h) in [(0, 5), (5, 0), (-1, 5), (i32::MAX, 5), (5, i32::MAX)] {
            assert!(Canvas::new(w, h).is_none());
        }
        let c = Canvas::new(10, 4).unwrap();
        assert_eq!((c.part(2, 1, 5).len(), c.part(-3, 0, 500).len(), c.part(0, 9, 10).len()), (15, 40, 0));
    }

    #[test]
    fn a_reader_that_never_answers_is_replaced_a_few_times_only() {
        let mut r = Reader::default();
        let old = Instant::now().checked_sub(TOO_LONG * 2).unwrap();
        for i in 1..20u64 {
            let (ask, _keep) = channel();
            r.running = Some(Running { ask, waiting: Some(old) });
            // Nothing is sent after that, so the last question stays the one that counts.
            assert_eq!(r.ask(0, None), i.min(MOST_LOST.into()));
            assert_eq!(u64::from(r.lost), i.min(MOST_LOST.into()));
        }
        r.answered(3);
        assert_eq!(r.lost, MOST_LOST, "an old answer changes nothing");
        r.answered(MOST_LOST.into());
        assert_eq!(r.lost, 0);
        assert_eq!(r.ask(0, None), u64::from(MOST_LOST) + 1, "it goes on once the app answers again");
        r.stop();
        assert!(r.running.is_none());
    }

    /// Prints what is found on this computer: `cargo test -p countlet look_at_bars -- --ignored --nocapture`
    #[test]
    #[ignore = "for looking at real windows"]
    fn look_at_bars() {
        let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
        each_window(|h| {
            if is_suitable(h) {
                let t = Instant::now();
                let bar = read_title(h);
                println!("{:?} {:?} in {:?}: {bar:?}", owner(h), frame(h), t.elapsed());
            }
            false
        });
        let mut a = None;
        for h in taskbars() {
            for _ in 0..2 {
                let t = Instant::now();
                let bar = read_taskbar(h, &mut a);
                println!("taskbar {:?} in {:?}: {bar:?}", bounds(h), t.elapsed());
            }
        }
    }
}
