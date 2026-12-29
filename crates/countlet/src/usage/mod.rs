//! Usage tracking: which app is in front, and for how long.

pub mod browsers;
pub mod figures;
pub mod nights;
pub mod raw;
pub mod store;
mod watch;
mod watcher;

use countlet_core::{
    call::CallNotice,
    ahead::Ahead,
    care::{Cover, Notice, Reply, Warning},
    extension::{Day, Request, Times},
    focus::{FocusList, FocusNotice, Going},
    nights::{NightReport, Schedule},
    rules::Kind,
    settings::{HealthSettings, Keep, Limit, UsageSettings},
    usage::Ended,
};
use std::{
    collections::{BTreeSet, VecDeque},
    path::PathBuf,
    sync::{
        atomic::{AtomicIsize, Ordering},
        mpsc::{channel, Receiver, Sender},
        Arc, Mutex, MutexGuard, PoisonError,
    },
    thread::Builder,
    time::Duration,
};
use browsers::Connected;
use figures::{Figures, Reach};
use raw::{Part, Table};
use store::{Details, KnownApp};

/// The user is waiting while CountLet closes.
const LAST_WRITE: Duration = Duration::from_secs(2);

/// An app for the list from which exclusions are added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppRow {
    pub app: KnownApp,
    /// Something was recorded for it.
    pub recorded: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Report {
    Figures(Box<Figures>),
    Apps(Vec<AppRow>),
    /// The names of all saved sites.
    Sites(Vec<String>),
    /// Whether something of an option that was just turned off is saved.
    Has(Details, bool),
    /// The browsers whose extension is connected.
    Browsers(Vec<Connected>),
    /// The page of a browser in front, and its window, if nobody has said yet where its time counts.
    Unnamed(Option<(String, isize)>),
    /// What was found for the window of the extension. Nothing if that browser does not show it any more.
    Shown(Box<Look>, Option<Times>),
    /// All websites of today for one browser, with the number of its question.
    Day(isize, u32, Day),
    /// The saved words of such pages.
    Pages(Vec<String>),
    /// Why nothing is being saved, or nothing once it works again.
    Trouble(Option<&'static str>),
    /// So many seconds were spent today in the app of this window, as a step of the regular reminder.
    Pill { secs: i64, window: isize },
    /// Another app is in front now, so the pill no longer fits.
    PillOver,
    Notice(Notice),
    /// Nobody can see the screen any more.
    Locked,
    /// Something waits for the end of a call.
    CallNotice(CallNotice),
    /// The focus that is running, or nothing.
    Focus(Option<Going>),
    /// With the window of the focus where the user was last, or 0.
    FocusNotice(FocusNotice, isize),
    /// The app or website in front is about to be paused after so many milliseconds, or no longer.
    Warning(Option<(Warning, i64)>),
    /// The pause screens belong over these windows, and nowhere else.
    Covers(Vec<(Cover, isize)>),
    /// Today's time for each limit that was asked for, in milliseconds.
    Spent(Vec<i64>),
    /// Today's time in all apps, and in so many milliseconds each the next break and the end of the focus.
    Glance { today: Option<i64>, rest: Option<i64>, focus: Option<i64> },
    /// How long it is until the reminders that repeat. It is told when that changes, not as the time goes by.
    Ahead(Ahead),
    /// The last nights, the oldest first.
    Nights(Vec<NightReport>),
    /// Whether the user corrected any night.
    HasNights(bool),
    /// Whether deleting worked.
    Deleted(bool),
    /// Whether time was saved for this part of a website.
    HasAddress(String, bool),
    /// Some rows as they are saved.
    Rows(Table, Part),
    /// Whether a table could be written to the file that the user chose.
    Written(bool),
}

/// What the window of the extension wants, on its way through the usage thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Look {
    pub relay: isize,
    /// The number of the question.
    pub id: u32,
    /// See `Shown::key`.
    pub name: String,
    /// The daily limit that holds for it.
    pub limit: Option<Limit>,
    pub request: Request,
    /// What the user has to hear with the answer.
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    /// The time to look at. What the settings except is left out.
    Figures(Reach, Box<UsageSettings>),
    Apps,
    Sites,
    /// The words of all saved pages of browsers.
    Pages,
    /// Whether each browser lets the extension see private windows. The answers come one by one.
    Access,
    Has(Details),
    Spent(Vec<Limit>),
    /// For the tray icon.
    Glance,
    Focus,
    Nights(Schedule),
    /// The date of a night such as 20261223, and when the user slept, or nothing for the estimate.
    CorrectNight(i64, Option<(i64, i64)>, Schedule),
    HasNights,
    ForgetNights,
    /// Apps or websites, in lower case.
    ForgetNames(Kind, BTreeSet<String>),
    ForgetDetails(Details),
    ForgetOlder(Keep),
    DeleteAll,
    /// Whether a browser shows this in front, and its time of today.
    Shown(Box<Look>),
    Day(isize, u32),
    HasAddress(String),
    /// The time stays with the website.
    ForgetAddress(String),
    /// The table, the first row and how many.
    Rows(Table, i64, i64),
    DeleteRow(Table, i64),
    Write(Table, PathBuf),
}

impl Ask {
    fn deletes(&self) -> bool {
        matches!(
            self,
            Ask::ForgetNames(..)
                | Ask::ForgetDetails(_)
                | Ask::ForgetOlder(_)
                | Ask::ForgetNights
                | Ask::ForgetAddress(_)
                | Ask::DeleteRow(..)
                | Ask::DeleteAll
        )
    }
}

enum Order {
    Set(UsageSettings),
    Care(HealthSettings),
    Reply(Reply),
    /// Begins a focus, or ends the one that runs.
    Focus(Option<FocusList>),
    /// A break covers the screens from now on, or no longer.
    Break(bool),
    /// A call has begun or ended.
    Call(bool),
    /// The app of this window under a pause screen is about to be asked to close.
    Closing(isize),
    Ask(Ask),
    End(Ended),
}

struct Running {
    orders: Sender<Order>,
    /// The window of the thread, or 0.
    window: Arc<AtomicIsize>,
    failed: Arc<std::sync::atomic::AtomicBool>,
}

impl Running {
    fn order(&self, o: Order) {
        // The thread looks for orders by itself once its window exists.
        if self.orders.send(o).is_ok() {
            watch::wake(self.window.load(Ordering::SeqCst));
        }
    }
}

pub struct Usage<T> {
    path: PathBuf,
    tell: T,
    running: Option<Running>,
    /// Held by the one thread that may use the database.
    turn: Arc<Mutex<()>>,
    /// Each worker holds a sender from before spawn until after its last database operation.
    workers: (Sender<()>, Receiver<()>),
    shown: Shown,
    waiting: Arc<Mutex<Questions>>,
}

/// While tracking is off, one worker drains the queue, including arrivals during a read.
#[derive(Default)]
struct Questions {
    pending: VecDeque<Ask>,
    active: bool,
}

impl Questions {
    /// True only for the caller that must start a worker.
    fn enqueue(&mut self, ask: Ask) -> bool {
        self.pending.push_back(ask);
        !std::mem::replace(&mut self.active, true)
    }

    fn take(&mut self) -> Option<Ask> {
        let ask = self.pending.pop_front();
        if ask.is_none() {
            self.active = false;
        }
        ask
    }
}

/// The website in each window of a browser that CountLet hears from.
type Shown = Arc<Mutex<Vec<(isize, String)>>>;

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<T: Fn(Report) + Send + Clone + 'static> Usage<T> {
    pub fn new(path: PathBuf, tell: T) -> Self {
        Usage { path, tell, running: None, turn: Arc::default(), workers: channel(), shown: Arc::default(), waiting: Arc::default() }
    }

    /// Starts, stops or updates the thread. Never waits.
    pub fn set(&mut self, s: &UsageSettings, wall: i64) {
        if !s.runs_at(wall) {
            self.stop(if s.on { Ended::Paused } else { Ended::Off });
            return;
        }
        if self.running.as_ref().is_some_and(|r| r.failed.load(Ordering::SeqCst)) {
            self.stop(Ended::Off);
        }
        let begins = self.running.is_none();
        if begins {
            self.running = self.start();
        }
        if let Some(r) = &self.running {
            r.order(Order::Set(s.clone()));
            if begins {
                // It has the database until tracking ends, so it also answers what still waits.
                locked(&self.waiting).pending.drain(..).for_each(|a| r.order(Order::Ask(a)));
            }
        }
    }

    /// Call it after `set`. Without a running thread there is nothing to remind of.
    pub fn care(&self, s: &HealthSettings) {
        if let Some(r) = &self.running {
            r.order(Order::Care(s.clone()));
        }
    }

    pub fn reply(&self, a: Reply) {
        if let Some(r) = &self.running {
            r.order(Order::Reply(a));
        }
    }

    /// Only a running thread can watch over a focus.
    pub fn focus(&self, list: Option<FocusList>) {
        if let Some(r) = &self.running {
            r.order(Order::Focus(list));
        }
    }

    /// The time of a break that covers the screens belongs to no app.
    pub fn in_break(&self, on: bool) {
        if let Some(r) = &self.running {
            r.order(Order::Break(on));
        }
    }

    pub fn in_call(&self, on: bool) {
        if let Some(r) = &self.running {
            r.order(Order::Call(on));
        }
    }

    pub fn closes_covered(&self, window: isize) {
        if let Some(r) = &self.running {
            r.order(Order::Closing(window));
        }
    }

    /// The website in this window, if CountLet may know it.
    pub fn site_in(&self, window: isize) -> Option<String> {
        locked(&self.shown).iter().find(|(w, _)| *w == window).map(|(_, site)| site.clone())
    }

    pub fn folder(&self) -> Option<PathBuf> {
        self.path.parent().map(PathBuf::from)
    }

    fn start(&self) -> Option<Running> {
        let (orders, inbox) = channel();
        let alive = self.workers.0.clone();
        let failed = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let failure = failed.clone();
        let window = Arc::new(AtomicIsize::new(0));
        let (path, tell, turn, place) = (self.path.clone(), self.tell.clone(), self.turn.clone(), window.clone());
        let shown = self.shown.clone();
        let thread = Builder::new().name("usage".into()).spawn(move || {
            let _alive = alive;
            let _turn = locked(&turn);
            watch::run(path, tell, inbox, &place, shown, &failure);
        });
        if let Err(e) = thread {
            crate::diag::failed(countlet_core::health::Problem::UsageStart, e.raw_os_error().unwrap_or(-1));
            (self.tell)(Report::Trouble(Some(watch::NOT_STARTED)));
            return None;
        }
        Some(Running { orders, window, failed })
    }

    fn stop(&mut self, why: Ended) {
        if let Some(r) = self.running.take() {
            r.order(Order::End(why));
        }
    }

    /// The answer comes as a report.
    pub fn ask(&self, a: Ask) {
        if let Some(r) = &self.running {
            r.order(Order::Ask(a));
            return;
        }
        let (path, tell, turn, waiting) = (self.path.clone(), self.tell.clone(), self.turn.clone(), self.waiting.clone());
        let mut queue = locked(&self.waiting);
        if !queue.enqueue(a) {
            return;
        }
        let alive = self.workers.0.clone();
        let thread = Builder::new().name("usage question".into()).spawn(move || {
            let _alive = alive;
            let _turn = locked(&turn);
            loop {
                let Some(a) = locked(&waiting).take() else { return };
                tell(watch::answer_alone(&path, a));
            }
        });
        if thread.is_err() {
            queue.active = false;
            let rejected = queue.pending.pop_back().unwrap();
            drop(queue);
            (self.tell)(if rejected.deletes() { Report::Deleted(false) } else { Report::Trouble(Some(watch::NOT_STARTED)) });
        }
    }

    /// CountLet closes: writes what is left, and waits for it.
    pub fn end(&mut self, why: Ended) {
        self.stop(why);
        let (alive, ended) = std::mem::replace(&mut self.workers, channel());
        drop(alive);
        let _ = ended.recv_timeout(LAST_WRITE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::clock::utc;
    use std::{fs, time::Instant};

    fn usage(name: &str) -> (Usage<impl Fn(Report) + Send + Clone + 'static>, Receiver<Report>, PathBuf) {
        let dir = crate::scratch::folder(&format!("usage-{name}"));
        let _ = fs::remove_dir_all(&dir);
        let (send, reports) = channel();
        let path = dir.join("usage.db");
        (Usage::new(path.clone(), move |r| drop(send.send(r))), reports, path)
    }

    fn next(reports: &Receiver<Report>) -> Report {
        reports.recv_timeout(Duration::from_secs(8)).unwrap()
    }

    fn on() -> UsageSettings {
        UsageSettings { on: true, ..Default::default() }
    }

    #[test]
    fn off_leaves_nothing_running() {
        let (mut u, _reports, path) = usage("off");
        u.set(&UsageSettings::default(), utc());
        assert!(u.running.is_none());
        u.set(&on(), utc());
        let window = u.running.as_ref().unwrap().window.clone();
        while window.load(Ordering::SeqCst) == 0 {
            std::thread::sleep(Duration::from_millis(5));
        }
        let first = window.load(Ordering::SeqCst);
        u.set(&on(), utc());
        assert_eq!(u.running.as_ref().unwrap().window.load(Ordering::SeqCst), first, "the same thread goes on");
        // A pause ends it as well.
        u.set(&UsageSettings { paused_until: Some(utc() + 60_000), ..on() }, utc());
        assert!(u.running.is_none());
        u.end(Ended::Quit);
        assert!(u.turn.try_lock().is_ok(), "the thread is gone");
        assert_eq!(window.load(Ordering::SeqCst), 0);
        fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn arrivals_during_a_read_reuse_the_worker_until_it_exits() {
        let mut queue = Questions::default();
        assert!(queue.enqueue(Ask::Sites));
        for _ in 0..100 {
            assert_eq!(queue.take(), Some(Ask::Sites));
            assert!(!queue.enqueue(Ask::Sites));
        }
        assert_eq!(queue.take(), Some(Ask::Sites));
        assert_eq!(queue.take(), None);
        assert!(queue.enqueue(Ask::Apps));
    }

    #[test]
    fn quitting_waits_for_questions_even_before_tracking_starts() {
        let (mut u, reports, _) = usage("quit-queued");
        u.ask(Ask::DeleteAll);
        u.ask(Ask::Sites);
        u.end(Ended::Quit);
        assert_eq!(reports.try_recv(), Ok(Report::Deleted(true)));
        assert_eq!(reports.try_recv(), Ok(Report::Sites(Vec::new())));
    }

    #[test]
    fn questions_work_while_it_is_off_and_make_no_file() {
        let (u, reports, path) = usage("ask");
        u.ask(Ask::Figures(Reach::Today, Box::default()));
        assert!(matches!(next(&reports), Report::Figures(f) if f.ms == 0 && f.apps.is_empty()));
        for a in [Ask::ForgetNames(Kind::Apps, ["a.exe".to_owned()].into()), Ask::ForgetOlder(Keep::Forever), Ask::DeleteAll] {
            u.ask(a);
            assert_eq!(next(&reports), Report::Deleted(true));
        }
        assert!(!path.exists());
    }

    /// A list that is asked for after a deletion must not still show what was deleted.
    #[test]
    fn answers_come_in_the_order_of_the_questions() {
        let (u, reports, _) = usage("order");
        let held = u.turn.lock().unwrap();
        for i in 0..40 {
            u.ask(if i % 2 == 0 { Ask::ForgetOlder(Keep::Forever) } else { Ask::Sites });
        }
        std::thread::sleep(Duration::from_millis(50));
        drop(held);
        for i in 0..40 {
            assert_eq!(next(&reports), if i % 2 == 0 { Report::Deleted(true) } else { Report::Sites(Vec::new()) }, "{i}");
        }
    }

    #[test]
    fn a_question_is_not_left_waiting_when_tracking_begins() {
        let (mut u, reports, path) = usage("begins");
        let turn = u.turn.clone();
        let held = turn.lock().unwrap();
        u.ask(Ask::ForgetOlder(Keep::Forever));
        u.set(&on(), utc());
        drop(held);
        let found = (0..3).any(|_| next(&reports) == Report::Deleted(true));
        assert!(found);
        u.end(Ended::Quit);
        fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn delete_all_works_while_recording() {
        let (mut u, reports, path) = usage("delete");
        u.set(&on(), utc());
        u.ask(Ask::Figures(Reach::Week, Box::default()));
        assert_eq!(next(&reports), Report::Trouble(None), "an old problem on the page is taken back");
        assert!(matches!(next(&reports), Report::Figures(_)));
        u.ask(Ask::DeleteAll);
        assert_eq!(next(&reports), Report::Deleted(true));
        u.end(Ended::Quit);
        fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn a_folder_that_cannot_be_used_is_reported() {
        let (mut u, reports, path) = usage("trouble");
        fs::write(path.parent().unwrap(), "a file, not a folder").unwrap();
        u.set(&on(), utc());
        u.ask(Ask::Figures(Reach::Today, Box::default()));
        assert_eq!(next(&reports), Report::Trouble(Some(watch::NOT_SAVED)));
        let start = Instant::now();
        u.end(Ended::Quit);
        assert!(start.elapsed() < Duration::from_secs(3));
        fs::remove_file(path.parent().unwrap()).unwrap();
    }
}
