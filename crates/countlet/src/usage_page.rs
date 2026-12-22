//! The usage tracking page, and the switch in the quick panel.

use crate::{
    app::App,
    dialogs::{at, put},
    usage::{AppRow, Ask, Report},
    win::clock,
    AppEntry, Live,
};
use countlet_core::{
    settings::{Keep, Unit, UsageSettings, MAX_AWAY_MINS, MAX_KEEP},
    status::{paused_text, recorded_text},
};
use slint::{SharedString, TimerMode, VecModel};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

const HOUR: i64 = 3_600_000;
const UNITS: [Unit; 3] = [Unit::Days, Unit::Months, Unit::Years];

#[derive(Debug, Clone, PartialEq, Eq)]
enum Question {
    SaveFiles,
    DeleteFiles,
    /// File and name of an app that was just excepted.
    DeleteApp(String, String),
    DeleteOlder(Keep),
    DeleteAll,
}

impl Question {
    /// Title, detail, the main answer and the other one.
    fn texts(&self) -> [String; 4] {
        let texts = |a: &str, b: &str, c: &str, d: &str| [a, b, c, d].map(str::to_owned);
        match self {
            Question::SaveFiles => texts(
                "Save file names?",
                "File names can reveal work, clients and personal matters.",
                "Save file names",
                "",
            ),
            Question::DeleteFiles => {
                texts("Delete the saved file names too?", "Countlet has stopped saving them.", "Delete", "Keep")
            }
            Question::DeleteApp(_, name) => texts(
                "Delete its earlier data?",
                &format!("{name} will not be recorded any more. Countlet can also delete what it has recorded for it."),
                "Delete",
                "Keep",
            ),
            Question::DeleteOlder(keep) => texts(
                "Delete older data now?",
                &format!("Everything older than {} will be deleted.", keep.text()),
                "Delete",
                "",
            ),
            Question::DeleteAll => texts("Delete all usage data?", "This cannot be undone.", "Delete", ""),
        }
    }
}

#[derive(Default)]
pub struct UsagePage {
    today: RefCell<String>,
    trouble: Cell<&'static str>,
    question: RefCell<Option<Question>>,
    /// File names were turned off, and it is not known yet whether any are saved.
    files_off: Cell<bool>,
    /// An app was just excepted, and it is not known yet whether it has data.
    excepting: RefCell<Option<String>>,
    known: RefCell<Vec<AppRow>>,
    rows: Rc<VecModel<AppEntry>>,
}

impl UsagePage {
    pub fn end_question(&self) {
        self.question.take();
        self.files_off.set(false);
        self.excepting.take();
    }

    /// The name of an app, or its file without the ending if it was not seen lately.
    fn name_of(&self, exe: &str) -> String {
        let known = self.known.borrow();
        let name = known.iter().find(|r| r.app.exe.eq_ignore_ascii_case(exe)).map(|r| r.app.name.clone());
        name.unwrap_or_else(|| exe.trim_end_matches(".exe").to_owned())
    }
}

impl App {
    pub fn start_usage(&self) {
        self.apply_usage();
    }

    /// Makes the recording follow the settings.
    fn apply_usage(&self) {
        let now = clock::utc();
        {
            let mut s = self.settings().borrow_mut();
            if s.usage.paused_until.is_some() && !s.usage.is_paused(now) {
                s.usage.paused_until = None;
            }
        }
        let u = self.settings().borrow().usage.clone();
        self.usage().borrow_mut().set(&u, now);
        self.set_tip(match (u.on, u.is_paused(now)) {
            (false, _) => "Countlet",
            (true, true) => "Countlet, usage paused",
            (true, false) => "Countlet, recording usage",
        });
        match u.paused_until.filter(|_| u.on) {
            Some(until) => {
                // The clock can be changed meanwhile, so it looks again at least every minute.
                let wait = Duration::from_millis((until - now).clamp(100, 60_000) as u64);
                let f = self.link(|a, ()| a.check_usage_pause());
                self.usage_check().start(TimerMode::SingleShot, wait, move || f(()));
            }
            None => self.usage_check().stop(),
        }
    }

    pub fn check_usage_pause(&self) {
        let u = self.settings().borrow().usage.clone();
        if !u.on || u.paused_until.is_none() {
            return;
        }
        self.apply_usage();
        if self.settings().borrow().usage.paused_until.is_none() {
            self.changed();
        }
    }

    fn change_usage(&self, change: impl FnOnce(&mut UsageSettings)) {
        change(&mut self.settings().borrow_mut().usage);
        self.apply_usage();
        self.changed();
    }

    fn ask_usage(&self, a: Ask) {
        self.usage().borrow().ask(a);
    }

    pub fn usage_news(&self, r: Report) {
        let page = &self.dialogs.usage;
        match r {
            Report::Today(t) => *page.today.borrow_mut() = recorded_text(t.secs, t.visits),
            Report::Trouble(why) => {
                page.trouble.set(why.unwrap_or_default());
                // The answer will not come, so ask to be safe.
                if why.is_some() && page.files_off.take() {
                    page.question.replace(Some(Question::DeleteFiles));
                }
            }
            Report::Apps(rows) => {
                page.known.replace(rows);
                self.add_excepted();
                if let Some(exe) = page.excepting.take() {
                    let known = page.known.borrow();
                    let row = known.iter().find(|r| r.recorded && r.app.exe.eq_ignore_ascii_case(&exe));
                    if let Some(app) = row.map(|r| r.app.clone()) {
                        page.question.replace(Some(Question::DeleteApp(app.exe, app.name)));
                    }
                }
            }
            Report::HasFiles(some) => {
                if page.files_off.take() && some {
                    page.question.replace(Some(Question::DeleteFiles));
                }
            }
            Report::Deleted(true) => self.ask_usage(Ask::Today),
            Report::Deleted(false) => self.show_message("The usage data could not be deleted"),
        }
        self.fill();
    }

    pub fn fill_usage(&self, u: &UsageSettings) {
        let page = &self.dialogs.usage;
        let left = u.paused_until.map_or(0, |until| (until - clock::utc()).max(0)) as u64;
        let paused = if u.on && left > 0 { paused_text(left / 1000, clock::secs_of_day()) } else { String::new() };
        let excepted: Vec<_> = u.excepted.iter().map(|e| page.name_of(e)).collect();
        let excepted = if excepted.is_empty() { "None".into() } else { excepted.join(", ") };
        self.fill_apps(u);
        let (count, unit) = match u.keep {
            Keep::For(n, unit) => (n.into(), UNITS.iter().position(|x| *x == unit).unwrap_or(0) as i32),
            Keep::Forever => (1, UNITS.len() as i32),
        };
        let question = page.question.borrow().as_ref().map(Question::texts).unwrap_or_default();
        let [title, detail, first, second] = question.map(SharedString::from);
        self.each_live(|l| {
            l.set_usage_on(u.on);
            l.set_usage_paused(paused.as_str().into());
            l.set_usage_today(page.today.borrow().as_str().into());
            l.set_usage_trouble(page.trouble.get().into());
            l.set_away_mins(u.away_mins.into());
            l.set_usage_files(u.files);
            l.set_excepted_text(excepted.as_str().into());
            l.set_keep_count(count);
            l.set_keep_unit(unit);
            l.set_usage_detail(detail.clone());
            l.set_usage_first(first.clone());
            l.set_usage_second(second.clone());
            l.set_usage_title(title.clone());
        });
    }

    fn fill_apps(&self, u: &UsageSettings) {
        let page = &self.dialogs.usage;
        let known = page.known.borrow();
        for (i, r) in known.iter().enumerate() {
            let entry = AppEntry { name: r.app.name.as_str().into(), excepted: u.is_excepted(&r.app.exe) };
            put(&page.rows, i, entry);
        }
        while slint::Model::row_count(&*page.rows) > known.len() {
            page.rows.remove(known.len());
        }
    }

    /// Those that were excepted earlier may be neither recorded nor open.
    fn add_excepted(&self) {
        let page = &self.dialogs.usage;
        let missing: Vec<_> = {
            let known = page.known.borrow();
            let s = self.settings().borrow();
            let is_known = |e: &String| known.iter().any(|r| r.app.exe.eq_ignore_ascii_case(e));
            s.usage.excepted.iter().filter(|e| !is_known(e)).cloned().collect()
        };
        let mut known = page.known.borrow_mut();
        for exe in missing {
            let name = exe.trim_end_matches(".exe").to_owned();
            known.push(AppRow { app: crate::usage::store::KnownApp { exe, name }, recorded: false });
        }
    }

    pub fn connect_usage(&self, l: &Live<'_>) {
        l.set_apps(self.dialogs.usage.rows.clone().into());
        l.on_set_usage(self.link(|a, on| {
            a.change_usage(|u| {
                u.on = on;
                u.paused_until = None;
            });
            a.dialogs.usage.trouble.set("");
            a.ask_usage(Ask::Today);
        }));
        let f = self.link(|a, ()| {
            a.ask_usage(Ask::Today);
            if a.dialogs.usage.known.borrow().is_empty() {
                a.ask_usage(Ask::Apps);
            }
        });
        l.on_look_at_usage(move || f(()));
        l.on_pause_usage(self.link(|a, how| {
            let until = match how {
                1 => Some(clock::utc() + HOUR),
                2 => Some(clock::next_day()),
                _ => None,
            };
            a.change_usage(|u| u.paused_until = until);
        }));
        l.on_set_away(self.link(|a, n: i32| {
            a.change_usage(|u| u.away_mins = n.clamp(1, MAX_AWAY_MINS.into()) as u8);
        }));
        l.on_set_files(self.link(|a, on| {
            let page = &a.dialogs.usage;
            if on {
                page.question.replace(Some(Question::SaveFiles));
                a.fill();
            } else {
                a.change_usage(|u| u.files = false);
                page.files_off.set(true);
                a.ask_usage(Ask::HasFiles);
            }
        }));
        let f = self.link(|a, ()| a.ask_usage(Ask::Apps));
        l.on_list_apps(move || f(()));
        let f = self.link(|a, (i, on): (i32, bool)| {
            let Some(row) = usize::try_from(i).ok().and_then(|i| a.dialogs.usage.known.borrow().get(i).cloned())
            else {
                return;
            };
            a.change_usage(|u| u.except(&row.app.exe, on));
            if on {
                // This also writes what is still in memory, so the answer is up to date.
                a.dialogs.usage.excepting.replace(Some(row.app.exe));
                a.ask_usage(Ask::Apps);
            }
        });
        l.on_except_app(move |i, on| f((i, on)));
        let f = self.link(|a, (n, unit): (i32, i32)| {
            let n = n.clamp(1, MAX_KEEP.into()) as u16;
            let keep = at(&UNITS, unit).map_or(Keep::Forever, |unit| Keep::For(n, unit));
            if keep.is_shorter_than(a.settings().borrow().usage.keep) {
                a.dialogs.usage.question.replace(Some(Question::DeleteOlder(keep)));
                a.fill();
            } else {
                a.change_usage(|u| u.keep = keep);
            }
        });
        l.on_set_keep(move |n, unit| f((n, unit)));
        let f = self.link(|a, ()| a.open_usage_folder());
        l.on_open_usage_folder(move || f(()));
        let f = self.link(|a, ()| {
            a.dialogs.usage.question.replace(Some(Question::DeleteAll));
            a.fill();
        });
        l.on_delete_usage(move || f(()));
        l.on_answer_usage(self.link(App::answer_usage));
    }

    /// 0 is Cancel, 1 the main answer and 2 the other one.
    fn answer_usage(&self, answer: i32) {
        let Some(q) = self.dialogs.usage.question.take() else { return };
        match (q, answer) {
            (Question::SaveFiles, 1) => self.change_usage(|u| u.files = true),
            (Question::DeleteFiles, 1) => self.ask_usage(Ask::ForgetFiles),
            // Cancel also takes back the switch.
            (Question::DeleteFiles, 0) => self.change_usage(|u| u.files = true),
            (Question::DeleteApp(exe, _), 1) => {
                self.ask_usage(Ask::ForgetApp(exe));
            }
            (Question::DeleteApp(exe, _), 0) => self.change_usage(|u| u.except(&exe, false)),
            (Question::DeleteOlder(keep), 1) => {
                self.change_usage(|u| u.keep = keep);
                self.ask_usage(Ask::ForgetOlder(keep));
            }
            (Question::DeleteAll, 1) => self.ask_usage(Ask::DeleteAll),
            _ => {}
        }
        self.fill();
    }

    fn open_usage_folder(&self) {
        let opened = self.usage().borrow().folder().is_some_and(|dir| {
            std::fs::create_dir_all(&dir).is_ok() && std::process::Command::new("explorer.exe").arg(dir).spawn().is_ok()
        });
        if !opened {
            self.show_message("The folder could not be opened");
        }
    }
}
