//! Finds the free space in title bars and in the taskbar, in the most private way that works. A thread does it, so a slow
//! app never holds up CountLet.

use super::{
    ask::{self, Strip},
    bars::{is_open_app, is_suitable, is_taskbar, is_whole_screen, sum_of_windows},
    glimpse,
    hub::{tell, News},
    positions,
    program::{behind, class, Seen},
    screens::scale_at,
    theme::taskbar_is_light,
    window::{bounds, frame},
};
use crate::diag;
use countlet_core::{
    finding::{is_far_left, ways, Finding, Level},
    gaps::{self, Asked, Bar},
    geometry::Rect,
    health::Problem,
    settings::SnapSettings,
};
use std::{
    collections::BTreeMap,
    ffi::c_void,
    sync::mpsc::{channel, Receiver, Sender},
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::HWND,
    System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED},
    UI::{
        Accessibility::{IUIAutomation2, UIA_ButtonControlTypeId},
        WindowsAndMessaging::IsHungAppWindow,
    },
};

/// A thread that has not answered for this long is left behind, and the next question gets a new one.
const TOO_LONG: Duration = Duration::from_millis(1500);
/// Threads that may be left behind before CountLet stops asking for a while.
const MOST_LOST: u8 = 4;
/// A bar that takes longer to look at is looked at less often.
const SLOW: Duration = Duration::from_millis(20);
/// So many checks go by before something is looked at again that seemed to be the same.
const SELDOM: u32 = 40;
/// Places for TickLet that are looked at, from the window buttons on.
const GLIMPSES: i32 = 5;

/// What was found out about a window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub ticket: u64,
    pub window: isize,
    /// The key of its program.
    pub app: String,
    pub bar: Look,
    /// How it was found.
    pub by: Level,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Look {
    Bar(Bar),
    /// It is as it was the last time.
    Same,
    /// There is no free space, or the window does not tell.
    Unknown,
}

/// What the user allows, and what TickLet needs.
#[derive(Debug, Clone)]
pub struct Rules {
    pub finding: Finding,
    pub levels: BTreeMap<String, Level>,
    /// Width and height of TickLet in a title bar, with the room beside it.
    pub size: (i32, i32),
}

/// Why a window is looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum For {
    /// TickLet looks for a place there.
    Place,
    /// Whether everything is as before. TickLet has this place on the screen.
    Check(Rect),
    /// The user holds TickLet over it and can see for themselves what is free.
    Hand,
}

struct Question {
    ticket: u64,
    window: isize,
    what: For,
    rules: Rules,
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
    pub fn ask(&mut self, window: isize, what: For, rules: Rules) -> u64 {
        pretend!(|d| {
            self.ticket += 1;
            let (app, bar, by) = d.read_bar(window, what, &rules);
            tell(News::Bar(Found { ticket: self.ticket, window, app, bar, by }));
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
            if r.ask.send(Question { ticket: self.ticket, window, what, rules }).is_ok() {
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
    let mut worker = Worker::default();
    while let Ok(mut q) = questions.recv() {
        // Only the latest question matters.
        while let Ok(newer) = questions.try_recv() {
            q = newer;
        }
        let (app, bar, by) = worker.look(&q);
        tell(News::Bar(Found { ticket: q.ticket, window: q.window, app, bar, by }));
    }
    drop(worker);
    if com {
        unsafe { CoUninitialize() };
    }
}

/// What is known about the window that was looked at last.
#[derive(Default)]
struct Last {
    window: isize,
    width: i32,
    /// How its free space was found, if it was.
    by: Option<Level>,
    /// The windows that were open, for the taskbar.
    others: u64,
    took: Duration,
    checks: u32,
}

#[derive(Default)]
struct Worker {
    automation: Option<IUIAutomation2>,
    last: Last,
}

impl Worker {
    fn look(&mut self, q: &Question) -> (String, Look, Level) {
        let window = HWND(q.window as *mut c_void);
        let taskbar = is_taskbar(window);
        let others = if taskbar { sum_of_windows() } else { 0 };
        if let For::Check(place) = q.what {
            self.last.checks += 1;
            if self.is_same(window, place, others) {
                return (String::new(), Look::Same, self.last.by.unwrap_or(Level::Ask));
            }
        }
        let start = Instant::now();
        let (app, found) = if taskbar {
            (SnapSettings::TASKBAR.into(), self.taskbar(window).map(|b| (b, Level::Positions)))
        } else {
            self.title(window, q)
        };
        let width = bounds_width(window, taskbar);
        self.last = Last { window: q.window, width, by: found.as_ref().map(|f| f.1), others, took: start.elapsed(), checks: 0 };
        match found {
            Some((bar, by)) => (app, Look::Bar(bar), by),
            None => (app, Look::Unknown, Level::Ask),
        }
    }

    /// Whether it is not worth looking again.
    fn is_same(&self, window: HWND, place: Rect, others: u64) -> bool {
        let l = &self.last;
        let taskbar = is_taskbar(window);
        if l.window != window.0 as isize || l.width != bounds_width(window, taskbar) || l.others != others {
            return false;
        }
        let rested = l.checks.is_multiple_of(SELDOM);
        match l.by {
            _ if taskbar => !rested,
            Some(Level::Ask) => ask::is_still_free(window, place) || l.took > SLOW && !rested && !lies_in_strip(window, place),
            Some(Level::Positions) => !rested,
            Some(Level::Picture | Level::Hand) => true,
            None => l.took > SLOW && !rested,
        }
    }

    fn title(&mut self, window: HWND, q: &Question) -> (String, Option<(Bar, Level)>) {
        let nothing = (String::new(), None);
        if unsafe { IsHungAppWindow(window) }.as_bool() {
            return nothing;
        }
        let whole = frame(window).is_some_and(is_whole_screen);
        if !is_suitable(window) && !(is_open_app(window) && whole) {
            return nothing;
        }
        let (Seen::App(p), Some(strip)) = (behind(window), Strip::of(window)) else { return nothing };
        let app = p.key();
        let ways = ways(q.rules.finding, q.rules.levels.get(&app).copied(), &class(window));
        let found = self.first_that_works(window, &strip, &ways, q);
        (app, found)
    }

    fn first_that_works(&mut self, window: HWND, s: &Strip, ways: &[Level], q: &Question) -> Option<(Bar, Level)> {
        let by_hand = q.what == For::Hand;
        let bar = |free, height| Bar { width: s.width, top: s.hidden, height, free, dark: None };
        let mut poor = None;
        for way in ways {
            let found = match way {
                Level::Ask => match ask::free(window, s) {
                    (Asked::Free(free), height) => Some(bar(free, height)),
                    // It is still starting. Another way would be no better now.
                    (Asked::Silent, _) => return None,
                    (Asked::Nothing | Asked::Blocked, _) => None,
                },
                Level::Positions => {
                    self.automation = self.automation.take().or_else(positions::start);
                    self.automation.as_ref().and_then(|a| positions::free(a, window, s)).map(|free| bar(free, s.height))
                }
                Level::Picture if by_hand => None,
                Level::Picture => Some(plain_places(window, s, q.rules.size)).filter(|f| !f.is_empty()).map(|free| bar(free, s.height)),
                Level::Hand => Some(bar(vec![(0, s.end)], s.height)),
            };
            match found.filter(|b| !b.free.is_empty()) {
                Some(b) if *way == Level::Ask && is_far_left(&b.free, s.width) => poor = Some((b, *way)),
                Some(b) => return Some((b, *way)),
                None => {}
            }
        }
        poor.or_else(|| by_hand.then(|| (bar(vec![(0, s.end)], s.height), Level::Hand)))
    }

    fn taskbar(&mut self, window: HWND) -> Option<Bar> {
        let f = bounds(window)?;
        let scale = scale_at((f.x + f.w / 2, f.y));
        if f.w < f.h || unsafe { IsHungAppWindow(window) }.as_bool() {
            return None;
        }
        self.automation = self.automation.take().or_else(positions::start);
        let taken = positions::items(self.automation.as_ref()?, window, &[UIA_ButtonControlTypeId]).ok()?;
        if taken.is_empty() {
            return None;
        }
        let mut taken: Vec<(i32, i32)> =
            taken.iter().filter(|r| r.right > r.left && r.bottom > r.top).map(|r| (r.left - f.x, r.right - f.x)).collect();
        // The end of the taskbar shows the desktop when it is clicked.
        taken.push((f.w - (12.0 * scale) as i32, f.w));
        Some(Bar { width: f.w, top: 0, height: f.h, dark: Some(!taskbar_is_light()), free: gaps::free_between(f.w, &taken) })
    }
}

fn bounds_width(window: HWND, taskbar: bool) -> i32 {
    if taskbar { bounds(window) } else { frame(window) }.map_or(0, |f| f.w)
}

/// Whether TickLet is in the title bar and not somewhere else on the screen.
fn lies_in_strip(window: HWND, place: Rect) -> bool {
    let middle = place.y + place.h / 2;
    Strip::of(window).is_some_and(|s| (s.y..s.y + s.height).contains(&middle) && place.x >= s.x && place.x < s.x + s.width)
}

/// Those of the few places beside the window buttons on which nothing is drawn.
fn plain_places(window: HWND, s: &Strip, (w, h): (i32, i32)) -> Vec<(i32, i32)> {
    let y = s.y + (s.height - h) / 2;
    let mut free = Vec::new();
    for i in 1..=GLIMPSES {
        let x = s.end - i * w;
        if x < 0 {
            break;
        }
        if glimpse::is_plain(window, Rect::new(s.x + x, y, w, h)) {
            free.push((x, x + w));
            // The first one is the best one.
            break;
        }
    }
    free
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules() -> Rules {
        Rules { finding: Finding::default(), levels: BTreeMap::new(), size: (120, 27) }
    }

    #[test]
    fn a_reader_that_never_answers_is_replaced_a_few_times_only() {
        let mut r = Reader::default();
        let old = Instant::now().checked_sub(TOO_LONG * 2).unwrap();
        for i in 1..20u64 {
            let (ask, _keep) = channel();
            r.running = Some(Running { ask, waiting: Some(old) });
            // Nothing is sent after that, so the last question stays the one that counts.
            assert_eq!(r.ask(0, For::Place, rules()), i.min(MOST_LOST.into()));
            assert_eq!(u64::from(r.lost), i.min(MOST_LOST.into()));
        }
        r.answered(3);
        assert_eq!(r.lost, MOST_LOST, "an old answer changes nothing");
        r.answered(MOST_LOST.into());
        assert_eq!(r.lost, 0);
        assert_eq!(r.ask(0, For::Place, rules()), u64::from(MOST_LOST) + 1, "it goes on once the app answers again");
        r.stop();
        assert!(r.running.is_none());
    }

    #[test]
    fn a_window_that_is_gone_has_no_bar() {
        let mut w = Worker::default();
        for what in [For::Place, For::Hand, For::Check(Rect::new(0, 0, 10, 10))] {
            let q = Question { ticket: 1, window: 0, what, rules: rules() };
            assert_eq!(w.look(&q), (String::new(), Look::Unknown, Level::Ask));
        }
    }

    /// Prints what is found on this computer, without a name: `cargo test -p countlet look_at_bars -- --ignored --nocapture`
    #[test]
    #[ignore = "for looking at real windows"]
    fn look_at_bars() {
        use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
        let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let mut w = Worker::default();
        let mut seen = Vec::new();
        super::super::program::each_window(|_| false, |h, _| seen.push(h));
        for h in seen.into_iter().chain(super::super::bars::taskbars()) {
            let mut time = |what| {
                let start = Instant::now();
                let found = w.look(&Question { ticket: 1, window: h.0 as isize, what, rules: rules() });
                (found, start.elapsed())
            };
            let ((_, look, by), took) = time(For::Place);
            let check = if let Look::Bar(b) = &look {
                let f = if is_taskbar(h) { bounds(h) } else { frame(h) }.unwrap();
                let right = b.free.last().map_or(0, |g| g.1);
                Some(time(For::Check(Rect::new(f.x + right - 110, f.y + b.top + 3, 100, 26))))
            } else {
                None
            };
            println!("{} {by:?} in {took:?}: {look:?}\n    again {:?}", class(h), check.map(|c| (c.0 .1 == Look::Same, c.1)));
        }
    }
}
