//! Keeps TickLet in sight when a screenshot tool closes. Windows lifts the taskbar above every other window then, and the
//! interface thread would put TickLet back one or two pictures later, which is seen as a flicker.

use super::{bars, window::raise_over};
use std::{
    cell::{Cell, RefCell},
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering::SeqCst},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    System::Threading::{GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL},
    UI::{
        Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK},
        WindowsAndMessaging::*,
    },
};

/// Windows lifts the taskbar 3 to 10 ms after it has told that another window is in front.
const WATCH: Duration = Duration::from_millis(60);
/// More windows than anybody has above the taskbar.
const MOST: usize = 1000;

#[derive(Default)]
struct Shared {
    over: AtomicBool,
    /// Of the thread, once it can hear.
    thread: AtomicU32,
}

/// What the thread of a guard knows.
struct Post {
    own: isize,
    taskbar: isize,
    shared: Arc<Shared>,
    /// A screenshot tool was in front last.
    frozen: Cell<bool>,
}

thread_local! {
    static POST: RefCell<Option<Post>> = const { RefCell::new(None) };
}

struct Guard {
    own: isize,
    taskbar: isize,
    shared: Arc<Shared>,
}

/// Has a thread only while TickLet sits in the taskbar. It sleeps until another window comes to the front.
#[derive(Default)]
pub struct Steady(RefCell<Option<Guard>>);

impl Steady {
    /// `own` sits in this taskbar now, or in none.
    pub fn sits(&self, own: HWND, taskbar: Option<HWND>) {
        #[cfg(test)]
        if super::pretend::here().is_some() {
            return;
        }
        let wanted = taskbar.map(|t| (own.0 as isize, t.0 as isize));
        let mut guard = self.0.borrow_mut();
        if guard.as_ref().map(|g| (g.own, g.taskbar)) != wanted {
            // The old one goes first.
            *guard = None;
            *guard = wanted.map(|(own, taskbar)| Guard::new(own, taskbar));
        }
    }
}

impl Guard {
    fn new(own: isize, taskbar: isize) -> Guard {
        let shared = Arc::new(Shared::default());
        let post = Post { own, taskbar, shared: shared.clone(), frozen: Cell::new(false) };
        // Without it TickLet still comes back, only a little later.
        let _ = thread::Builder::new().name("steady".into()).spawn(move || stand(post));
        Guard { own, taskbar, shared }
    }
}

impl Drop for Guard {
    /// Doesn't wait: the thread may just be moving the window of the one who ends it.
    fn drop(&mut self) {
        self.shared.over.store(true, SeqCst);
        let thread = self.shared.thread.load(SeqCst);
        if thread != 0 {
            let _ = unsafe { PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
        }
    }
}

fn stand(post: Post) {
    let shared = post.shared.clone();
    POST.set(Some(post));
    unsafe {
        let mut m = MSG::default();
        // From here on it can be told to end.
        let _ = PeekMessageW(&mut m, None, WM_USER, WM_USER, PM_NOREMOVE);
        shared.thread.store(GetCurrentThreadId(), SeqCst);
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        let (event, flags) = (EVENT_SYSTEM_FOREGROUND, WINEVENT_OUTOFCONTEXT);
        let hook = SetWinEventHook(event, event, None, Some(on_front), 0, 0, flags);
        while !hook.is_invalid() && !shared.over.load(SeqCst) && GetMessageW(&mut m, None, 0, 0).0 > 0 {
            DispatchMessageW(&m);
        }
        let _ = UnhookWinEvent(hook);
    }
}

unsafe extern "system" fn on_front(_: HWINEVENTHOOK, _: u32, window: HWND, object: i32, child: i32, _: u32, _: u32) {
    if object != OBJID_WINDOW.0 || child != 0 {
        return;
    }
    // It may be called again while it moves the window.
    let _ = POST.try_with(|p| {
        if let Ok(p) = p.try_borrow() {
            p.iter().for_each(|p| p.changed(window));
        }
    });
}

impl Post {
    fn changed(&self, window: HWND) {
        if self.frozen.get() {
            let since = Instant::now();
            while since.elapsed() < WATCH && !self.shared.over.load(SeqCst) {
                self.hold();
                thread::yield_now();
            }
        }
        self.frozen.set(bars::is_frozen_by(window));
    }

    fn hold(&self) {
        let [own, taskbar] = [self.own, self.taskbar].map(|h| HWND(h as *mut _));
        if !is_above(own, taskbar) {
            raise_over(own, taskbar);
        }
    }
}

fn is_above(own: HWND, taskbar: HWND) -> bool {
    let mut above = std::iter::successors(Some(taskbar), |h| unsafe { GetWindow(*h, GW_HWNDPREV) }.ok()).skip(1);
    above.by_ref().take(MOST).any(|h| h == own)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::window;
    use windows::core::w;

    /// Nobody sees it.
    fn new_window() -> HWND {
        let style = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE;
        unsafe { CreateWindowExW(style, w!("Static"), None, WS_POPUP, 0, 0, 1, 1, None, None, None, None) }.unwrap()
    }

    #[test]
    fn it_comes_back_above_a_taskbar_that_was_lifted() {
        let (own, taskbar, cover) = (new_window(), new_window(), new_window());
        for h in [own, taskbar, cover] {
            unsafe { SetWindowPos(h, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) }.unwrap();
        }
        assert!(!is_above(own, taskbar) && is_above(cover, taskbar));
        let post = Post { own: own.0 as isize, taskbar: taskbar.0 as isize, shared: Arc::default(), frozen: Cell::new(false) };
        post.hold();
        assert!(is_above(own, taskbar) && is_above(cover, own), "but below what covers the taskbar");
        for h in [own, taskbar, cover] {
            let _ = unsafe { DestroyWindow(h) };
        }
    }

    /// What TickLet says lies partly behind it.
    #[test]
    fn it_stays_above_its_own_message() {
        let (own, taskbar, message, cover) = (new_window(), new_window(), new_window(), new_window());
        for h in [taskbar, own, cover] {
            unsafe { SetWindowPos(h, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) }.unwrap();
        }
        for h in [own, message] {
            assert!(window::belong_to(h, Some(taskbar)));
        }
        window::put_below(message, own);
        assert!(is_above(own, message) && is_above(message, taskbar));
        for _ in 0..3 {
            raise_over(own, taskbar);
            assert!(is_above(own, message) && is_above(message, taskbar) && is_above(cover, own));
        }
        // Also when something has put it below the message.
        window::put_below(own, message);
        raise_over(own, taskbar);
        assert!(is_above(own, message) && is_above(message, taskbar) && is_above(cover, own));
        window::put_below(own, message);
        window::keep_below(message, own);
        assert!(is_above(own, message) && is_above(message, taskbar) && is_above(cover, own));
        for h in [own, message, taskbar, cover] {
            let _ = unsafe { DestroyWindow(h) };
        }
    }

    #[test]
    fn its_thread_ends_with_it() {
        let (own, taskbar) = (new_window(), new_window());
        let steady = Steady::default();
        steady.sits(own, Some(taskbar));
        let shared = Arc::downgrade(&steady.0.borrow().as_ref().unwrap().shared);
        steady.sits(own, Some(taskbar));
        assert!(shared.upgrade().is_some(), "the same place needs no new one");
        steady.sits(own, None);
        let since = Instant::now();
        while shared.upgrade().is_some() && since.elapsed() < Duration::from_secs(10) {
            thread::sleep(Duration::from_millis(5));
        }
        assert!(shared.upgrade().is_none());
        for h in [own, taskbar] {
            let _ = unsafe { DestroyWindow(h) };
        }
    }
}
