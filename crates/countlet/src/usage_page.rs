//! The usage tracking page, and the switch in the quick panel.

use crate::{
    app::App,
    diag,
    dialogs::at,
    usage::{figures::Reach, store::Details, AppRow, Ask, Report},
    win::{clipboard, clock, link, window},
    AppEntry, Live,
};
use countlet_core::{
    health::Problem,
    log::What,
    mcp,
    rules::{Kind, Rules},
    settings::{Keep, Unit, UsageSettings, MAX_AWAY_MINS, MAX_KEEP},
    status::{paused_text, recorded_text},
};
use slint::{SharedString, Timer, TimerMode, VecModel};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    path::PathBuf,
    rc::Rc,
    time::Duration,
};

const HOUR: i64 = 3_600_000;
const UNITS: [Unit; 3] = [Unit::Days, Unit::Months, Unit::Years];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Question {
    /// To save sites, or private windows.
    Allow(Details),
    /// What an option saved that was just turned off.
    Details(Details),
    /// The rule in this line matches everything.
    Wide(Kind, usize, Box<[Rules; 2]>),
    /// Earlier data that the rules hide now: how much, and the names.
    Hidden { what: String, apps: BTreeSet<String>, sites: BTreeSet<String> },
    /// To clear the diagnostic log.
    Log,
    Older(Keep),
    All,
    /// To let AI apps read.
    Ai,
    /// The reminders or the sleep schedule need usage tracking.
    Track { sleep: bool },
    /// The corrected nights, after the sleep schedule was turned off.
    Nights,
}

impl Question {
    /// Title, detail, the main answer, the other one, and how to go back.
    fn texts(&self) -> [String; 5] {
        let texts = |a: &str, b: &str, c: &str| [a, b, c, "", "Cancel"].map(str::to_owned);
        match self {
            Question::Wide(kind, line, _) => {
                let what = if *kind == Kind::Apps { "app" } else { "website" };
                let detail = format!("The rule on line {line} matches everything, so no {what} would be recorded.");
                [format!("Exclude every {what}?"), detail, "Exclude all".into(), String::new(), "Go back".into()]
            }
            Question::Hidden { what, .. } => {
                let detail = format!("You recorded {what} before that your rules now exclude. This data is hidden from now on.");
                ["Delete the earlier data too?".into(), detail, "Delete".into(), "Keep hidden".into(), String::new()]
            }
            Question::Log => texts("Clear the diagnostic log?", "It can help to find the cause of a problem.", "Clear"),
            Question::Older(keep) => {
                let detail = format!("Everything older than {} will be deleted permanently.", keep.text());
                texts("Delete older data now?", &detail, "Delete")
            }
            Question::Allow(Details::Private) => texts(
                "Track private browsing time?",
                "Countlet records when a private window is in use, but never which website.",
                "Track",
            ),
            Question::Allow(_) => texts(
                "Save visited websites?",
                "Website names can reveal details about your health, finances, beliefs and relationships.",
                "Save websites",
            ),
            Question::Ai => texts(
                "Let AI apps read your usage?",
                "Most AI apps process data online, so what they read leaves this computer.",
                "Allow",
            ),
            Question::Details(which) => {
                let (title, what) = match which {
                    Details::Sites => ("Delete saved websites?", "websites"),
                    Details::Private => ("Delete saved private browsing time?", "private browsing time"),
                };
                let detail = format!("Countlet no longer saves {what}. You can also delete what it saved before.");
                [title.into(), detail, "Delete".into(), "Keep".into(), String::new()]
            }
            Question::Track { sleep } => {
                let what = if *sleep { "The sleep schedule needs" } else { "Reminders need" };
                let detail = format!("{what} to know when you use this computer and which app is in front. This data stays on this computer.");
                texts("Turn on usage tracking too?", &detail, "Turn on")
            }
            Question::Nights => {
                let mut t = texts("Delete the nights you corrected?", "Countlet no longer looks at your nights. You can also delete the times you entered.", "Delete");
                (t[3], t[4]) = ("Keep".into(), String::new());
                t
            }
            Question::All => texts("Delete all usage data?", "This can't be undone.", "Delete"),
        }
    }
}

#[derive(Default)]
pub struct UsagePage {
    today: RefCell<String>,
    trouble: Cell<&'static str>,
    question: RefCell<Option<Question>>,
    pub known: RefCell<Vec<AppRow>>,
    pub rows: Rc<VecModel<AppEntry>>,
    pub known_sites: RefCell<Vec<String>>,
    pub site_rows: Rc<VecModel<AppEntry>>,
    browsers: RefCell<Vec<String>>,
    /// Whether browsers were told where Countlet is.
    linked: Cell<Option<bool>>,
    copied: Cell<i32>,
    /// When an AI app last read something, in words.
    ai_read: RefCell<String>,
    copied_end: Timer,
}

/// "today at 14:05", or the date.
fn when(ms: i64, today: i64) -> String {
    let Some(t) = clock::local(ms) else { return "at an unknown time".into() };
    let day = match ms {
        _ if ms >= today => "today".into(),
        _ if ms >= clock::day_before(today) => "yesterday".into(),
        _ => {
            let months = [
                "January", "February", "March", "April", "May", "June", "July", "August", "September", "October",
                "November", "December",
            ];
            format!("{} {}", t.wDay, months[usize::from(t.wMonth.clamp(1, 12)) - 1])
        }
    };
    format!("{day} at {}", crate::rings::time_at(ms))
}

/// Browsers go by their file names here.
fn browser_name(exe: &str) -> String {
    let known = [
        ("chrome.exe", "Google Chrome"),
        ("msedge.exe", "Microsoft Edge"),
        ("brave.exe", "Brave"),
        ("vivaldi.exe", "Vivaldi"),
        ("opera.exe", "Opera"),
        ("chromium.exe", "Chromium"),
        ("firefox.exe", "Firefox"),
    ];
    let name = known.iter().find(|(e, _)| e.eq_ignore_ascii_case(exe)).map(|(_, name)| *name);
    name.unwrap_or(exe.trim_end_matches(".exe")).to_owned()
}

/// "None" or "3 rules".
pub fn rules_text(r: &Rules) -> String {
    match (r.faults().len(), r.count()) {
        (0, 0) => "None".into(),
        (0, 1) => "1 rule".into(),
        (0, n) => format!("{n} rules"),
        (1, _) => "1 rule needs to be corrected".into(),
        (n, _) => format!("{n} rules need to be corrected"),
    }
}

impl UsagePage {
    pub fn end_question(&self) {
        self.question.take();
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
        self.usage().borrow().care(&self.settings().borrow().health);
        self.set_tip(match (u.on, u.is_paused(now)) {
            (false, _) => "Countlet",
            (true, true) => "Countlet: usage tracking paused",
            (true, false) => "Countlet: tracking usage",
        });
        self.link_browsers(u.needs_browsers());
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

    /// Lets the extension reach Countlet only while the user wants to save something from it.
    fn link_browsers(&self, on: bool) {
        let page = &self.dialogs.usage;
        if page.linked.replace(Some(on)) == Some(on) {
            return;
        }
        if !on {
            page.browsers.take();
        }
        if let Some(folder) = self.browser_folder() {
            let done = link::register(&folder, on);
            if on && diag::check(Problem::LinkRegister, done).is_none() {
                page.linked.set(None);
                self.show_message("Couldn't connect Countlet to your browsers");
            }
        }
    }

    fn browser_folder(&self) -> Option<PathBuf> {
        self.usage().borrow().folder().map(|f| f.join("Browser"))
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

    pub fn change_usage(&self, change: impl FnOnce(&mut UsageSettings)) {
        let was = self.settings().borrow().usage.on;
        change(&mut self.settings().borrow_mut().usage);
        let on = self.settings().borrow().usage.on;
        if !on {
            // Nothing knows any more how long an app was used.
            let mut s = self.settings().borrow_mut();
            (s.health.on, s.health.sleep.on) = (false, false);
        }
        if on != was {
            diag::note(if on { What::TrackingOn } else { What::TrackingOff });
        }
        self.apply_usage();
        self.changed();
    }

    pub fn ask_question(&self, q: Question) {
        self.dialogs.usage.question.replace(Some(q));
        self.fill();
    }

    pub fn ask_usage(&self, a: Ask) {
        self.usage().borrow().ask(a);
    }

    pub fn usage_news(&self, r: Report) {
        let page = &self.dialogs.usage;
        match r {
            Report::Figures(f) => {
                if f.reach == Reach::Today {
                    *page.today.borrow_mut() = recorded_text(f.ms, f.visits);
                }
                self.take_figures(*f);
            }
            Report::Trouble(why) => page.trouble.set(why.unwrap_or_default()),
            Report::Apps(rows) => {
                page.known.replace(rows);
            }
            Report::Sites(names) => {
                page.known_sites.replace(names);
                self.look_for_hidden();
            }
            Report::Has(which, true) => {
                // It may have been turned on again meanwhile.
                let u = self.settings().borrow().usage.clone();
                let off = match &which {
                    Details::Sites => !u.sites,
                    Details::Private => !u.private,
                };
                if off && self.settings_in_view().is_some() {
                    page.question.replace(Some(Question::Details(which)));
                }
            }
            Report::Has(_, false) => {}
            Report::Browsers(exes) => {
                page.browsers.replace(exes.iter().map(|e| browser_name(e)).collect());
            }
            r @ (Report::Pill { .. } | Report::PillOver | Report::Cover(_) | Report::Notice(_) | Report::Spent(_) | Report::Nights(_) | Report::HasNights(_)) => {
                return self.care_news(r);
            }
            Report::Deleted(true) => {
                self.dialogs.rings.forget();
                self.ask_all_figures();
            }
            Report::Deleted(false) => self.show_message("Couldn't delete the usage data"),
        }
        self.fill();
    }

    pub fn fill_usage(&self, u: &UsageSettings) {
        let page = &self.dialogs.usage;
        let left = u.paused_until.map_or(0, |until| (until - clock::utc()).max(0)) as u64;
        let paused = if u.on && left > 0 { paused_text(left / 1000, clock::secs_of_day()) } else { String::new() };
        let (excepted, excepted_sites) = (rules_text(&u.hidden_apps), rules_text(&u.hidden_sites));
        self.fill_lists();
        let browsers = page.browsers.borrow().join(", ");
        self.fill_rings(!page.trouble.get().is_empty());
        let (count, unit) = match u.keep {
            Keep::For(n, unit) => (n.into(), UNITS.iter().position(|x| *x == unit).unwrap_or(0) as i32),
            Keep::Forever => (1, UNITS.len() as i32),
        };
        let question = page.question.borrow().as_ref().map(Question::texts).unwrap_or_default();
        let [title, detail, first, second, back] = question.map(SharedString::from);
        self.each_live(|l| {
            l.set_usage_on(u.on);
            l.set_usage_paused(paused.as_str().into());
            l.set_usage_today(page.today.borrow().as_str().into());
            l.set_usage_trouble(page.trouble.get().into());
            l.set_away_mins(u.away_mins.into());
            l.set_excepted_text(excepted.as_str().into());
            l.set_save_sites(u.sites);
            l.set_save_private(u.private);
            l.set_excepted_sites_text(excepted_sites.as_str().into());
            l.set_browsers(browsers.as_str().into());
            l.set_copied(page.copied.get());
            l.set_ai_on(u.ai.on);
            l.set_ai_sites(u.ai.sites);
            l.set_ai_private(u.ai.private);
            l.set_ai_read(page.ai_read.borrow().as_str().into());
            l.set_keep_count(count);
            l.set_keep_unit(unit);
            l.set_usage_detail(detail.clone());
            l.set_usage_first(first.clone());
            l.set_usage_second(second.clone());
            l.set_usage_back(back.clone());
            l.set_usage_title(title.clone());
        });
    }

    fn save_details(&self, which: Details, on: bool) {
        if on {
            self.dialogs.usage.question.replace(Some(Question::Allow(which)));
            return self.fill();
        }
        let private = which == Details::Private;
        self.change_usage(|u| {
            // Saving it again later must not share it silently.
            if private {
                (u.private, u.ai.private) = (false, false);
            } else {
                (u.sites, u.ai.sites) = (false, false);
            }
        });
        self.ask_usage(Ask::Has(which));
    }

    /// Writes the extension where the user can pick it.
    fn write_extension(&self) -> Option<PathBuf> {
        let folder = self.browser_folder()?;
        let done = link::write_extension(&folder, true).and_then(|_| link::write_extension(&folder, false));
        diag::check(Problem::LinkExtension, done)
    }

    pub fn copy(&self, which: i32, text: &str) {
        let d = &self.dialogs.usage;
        let Some(owner) = self.settings_in_view() else { return };
        if !clipboard::copy(owner, text) {
            return self.show_message("The clipboard is busy. Please try again");
        }
        d.copied.set(which);
        let f = self.link(|a, ()| {
            a.dialogs.usage.copied.set(0);
            a.fill();
        });
        d.copied_end.start(TimerMode::SingleShot, Duration::from_secs(2), move || f(()));
        self.fill();
    }

    fn connect_details(&self, l: &Live<'_>) {
        let page = &self.dialogs.usage;
        l.set_sites(page.site_rows.clone().into());
        // Shown without the user name, for whoever shares a picture of this window. Copying gives the real path.
        l.set_extension_folder(r"%LOCALAPPDATA%\Countlet\Browser\Extension".into());
        l.on_set_save_sites(self.link(|a, on| a.save_details(Details::Sites, on)));
        l.on_set_save_private(self.link(|a, on| a.save_details(Details::Private, on)));
        let f = self.link(|a, ()| {
            if a.write_extension().is_none() {
                a.show_message("Couldn't save the browser extension");
            }
        });
        l.on_look_for_browsers(move || f(()));
        let f = self.link(|a, ()| match a.write_extension() {
            Some(folder) => window::open_folder(&folder),
            None => a.show_message("Couldn't open the folder"),
        });
        l.on_open_extension_folder(move || f(()));
        l.on_copy(self.link(|a, which| {
            if which == 2 {
                let exe = std::env::current_exe().unwrap_or_default();
                return a.copy(which, &mcp::setup(&exe.to_string_lossy()));
            }
            let folder = a.browser_folder().map(|f| f.join("Extension").to_string_lossy().into_owned());
            a.copy(which, &folder.unwrap_or_default());
        }));
    }

    fn look_at_ai(&self) {
        let last = self.usage().borrow().folder().and_then(|f| crate::ai::last_read(&f.join("usage.db")));
        let text = match last {
            Some(t) => format!("Last read: {}", when(t, clock::day_start())),
            None => "No AI app has read your usage yet".into(),
        };
        if self.dialogs.usage.ai_read.replace(text.clone()) != text {
            self.fill();
        }
    }

    fn connect_ai(&self, l: &Live<'_>) {
        let f = self.link(|a, ()| a.look_at_ai());
        l.on_look_at_ai(move || f(()));
        l.on_set_ai(self.link(|a, on| {
            if on {
                a.dialogs.usage.question.replace(Some(Question::Ai));
                a.fill();
            } else {
                a.change_usage(|u| u.ai.on = false);
            }
        }));
        l.on_set_ai_sites(self.link(|a, on| a.change_usage(|u| u.ai.sites = on && u.sites)));
        l.on_set_ai_private(self.link(|a, on| a.change_usage(|u| u.ai.private = on && u.private)));
    }

    pub fn connect_usage(&self, l: &Live<'_>) {
        self.connect_ai(l);
        self.connect_details(l);
        self.connect_rules(l);
        self.connect_rings(l);
        l.set_apps(self.dialogs.usage.rows.clone().into());
        l.on_set_usage(self.link(|a, on| {
            a.change_usage(|u| {
                u.on = on;
                u.paused_until = None;
            });
            a.dialogs.usage.trouble.set("");
            a.ask_figures(Reach::Today);
        }));
        let f = self.link(|a, ()| {
            a.ask_figures(Reach::Today);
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
        let f = self.link(|a, (n, unit): (i32, i32)| {
            let n = n.clamp(1, MAX_KEEP.into()) as u16;
            let keep = at(&UNITS, unit).map_or(Keep::Forever, |unit| Keep::For(n, unit));
            if keep.is_shorter_than(a.settings().borrow().usage.keep) {
                a.dialogs.usage.question.replace(Some(Question::Older(keep)));
                a.fill();
            } else {
                a.change_usage(|u| u.keep = keep);
            }
        });
        l.on_set_keep(move |n, unit| f((n, unit)));
        let f = self.link(|a, ()| a.open_usage_folder());
        l.on_open_usage_folder(move || f(()));
        let f = self.link(|a, ()| {
            a.dialogs.usage.question.replace(Some(Question::All));
            a.fill();
        });
        l.on_delete_usage(move || f(()));
        l.on_answer_usage(self.link(App::answer_usage));
    }

    /// 0 is Cancel, 1 the main answer and 2 the other one.
    fn answer_usage(&self, answer: i32) {
        let Some(q) = self.dialogs.usage.question.take() else { return };
        match (q, answer) {
            (Question::Wide(_, _, rules), 1) => self.save_rules(*rules),
            (Question::Hidden { apps, sites, .. }, 1) => {
                for (kind, names) in [(Kind::Apps, apps), (Kind::Sites, sites)] {
                    if !names.is_empty() {
                        self.ask_usage(Ask::ForgetNames(kind, names));
                    }
                }
                self.ask_usage(Ask::Sites);
            }
            (Question::Log, 1) => self.clear_log(),
            (Question::Older(keep), 1) => {
                self.change_usage(|u| u.keep = keep);
                self.ask_usage(Ask::ForgetOlder(keep));
            }
            (Question::Ai, 1) => self.change_usage(|u| u.ai.on = true),
            (Question::Track { sleep }, 1) => {
                self.change_usage(|u| (u.on, u.paused_until) = (true, None));
                self.start_care(sleep);
            }
            (Question::Nights, 1) => self.ask_usage(Ask::ForgetNights),
            (Question::All, 1) => self.ask_usage(Ask::DeleteAll),
            (Question::Allow(Details::Private), 1) => self.change_usage(|u| u.private = true),
            (Question::Allow(_), 1) => self.change_usage(|u| u.sites = true),
            (Question::Details(which), 1) => {
                self.ask_usage(Ask::ForgetDetails(which));
                self.ask_usage(Ask::Sites);
            }
            _ => {}
        }
        self.fill();
    }

    fn open_usage_folder(&self) {
        match self.usage().borrow().folder().filter(|dir| std::fs::create_dir_all(dir).is_ok()) {
            Some(folder) => window::open_folder(&folder),
            None => self.show_message("Couldn't open the folder"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn when_an_ai_last_read() {
        let today = clock::midnight(2026, 12, 23).unwrap();
        let at = |ms: i64| when(today + ms, today);
        assert!(at(5 * HOUR).starts_with("today at 5:00"), "{}", at(5 * HOUR));
        assert!(at(-HOUR).starts_with("yesterday at "));
        assert!(at(-50 * HOUR).starts_with("20 December at "));
        assert_eq!(when(i64::MAX, today), "at an unknown time");
    }
}
