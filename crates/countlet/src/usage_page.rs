//! The usage tracking page, and the switch in the quick panel.

use crate::{
    app::App,
    dialogs::{at, put},
    usage::{figures::Reach, store::Details, AppRow, Ask, Report},
    win::{clipboard, clock, link, window},
    AppEntry, Live,
};
use countlet_core::{
    browser::{is_within, typed_site},
    mcp,
    settings::{Keep, Unit, UsageSettings, MAX_AWAY_MINS, MAX_KEEP},
    status::{paused_text, recorded_text},
};
use slint::{Model, SharedString, Timer, TimerMode, VecModel};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    time::Duration,
};

const HOUR: i64 = 3_600_000;
const UNITS: [Unit; 3] = [Unit::Days, Unit::Months, Unit::Years];

#[derive(Debug, Clone, PartialEq, Eq)]
enum Question {
    /// To save sites, or private windows.
    Allow(Details),
    /// What an option saved that was just turned off, or a site that was just excepted.
    Details(Details),
    /// File and name of an app that was just excepted.
    App(String, String),
    Older(Keep),
    All,
    /// To let AI apps read.
    Ai,
}

impl Question {
    /// Title, detail, the main answer and the other one.
    fn texts(&self) -> [String; 4] {
        let texts = |a: &str, b: &str, c: &str, d: &str| [a, b, c, d].map(str::to_owned);
        match self {
            Question::App(_, name) => texts(
                "Delete its earlier data?",
                &format!("{name} will not be recorded any more. Countlet can also delete what it has recorded for it."),
                "Delete",
                "Keep",
            ),
            Question::Older(keep) => texts(
                "Delete older data now?",
                &format!("Everything older than {} will be deleted.", keep.text()),
                "Delete",
                "",
            ),
            Question::Allow(Details::Private) => texts(
                "Record private windows?",
                "This records that you used private browsing, and when. Never which site.",
                "Record",
                "",
            ),
            Question::Allow(_) => texts(
                "Save websites?",
                "The sites you visit can reveal health, money, beliefs and relationships.",
                "Save websites",
                "",
            ),
            Question::Ai => texts(
                "Let AI apps read your usage?",
                "Most AI apps run in the cloud. What the AI reads leaves this computer.",
                "Allow reading",
                "",
            ),
            Question::Details(which) => {
                let (title, what) = match which {
                    Details::Sites => ("Delete the saved websites?".into(), "websites".into()),
                    Details::Private => ("Delete what was saved of private windows?".into(), "private windows".into()),
                    Details::Site(name) => ("Delete its earlier data?".into(), name.clone()),
                };
                let detail = format!("Countlet does not save {what} any more. It can also delete what it has.");
                [title, detail, "Delete".into(), "Keep".into()]
            }
            Question::All => texts("Delete all usage data?", "This cannot be undone.", "Delete", ""),
        }
    }
}

#[derive(Default)]
pub struct UsagePage {
    today: RefCell<String>,
    trouble: Cell<&'static str>,
    question: RefCell<Option<Question>>,
    /// An app was just excepted, and it is not known yet whether it has data.
    excepting: RefCell<Option<String>>,
    known: RefCell<Vec<AppRow>>,
    rows: Rc<VecModel<AppEntry>>,
    known_sites: RefCell<Vec<String>>,
    site_rows: Rc<VecModel<AppEntry>>,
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

impl UsagePage {
    pub fn end_question(&self) {
        self.question.take();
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
            if link::register(&folder, on).is_err() && on {
                page.linked.set(None);
                self.show_message("Browsers could not be told about Countlet");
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
            Report::Figures(f) => {
                if f.reach == Reach::Today {
                    *page.today.borrow_mut() = recorded_text(f.ms, f.visits);
                }
                self.take_figures(*f);
            }
            Report::Trouble(why) => page.trouble.set(why.unwrap_or_default()),
            Report::Apps(rows) => {
                page.known.replace(rows);
                self.add_excepted();
                if let Some(exe) = page.excepting.take() {
                    let known = page.known.borrow();
                    let row = known.iter().find(|r| r.recorded && r.app.exe.eq_ignore_ascii_case(&exe));
                    if let Some(app) = row.map(|r| r.app.clone()) {
                        page.question.replace(Some(Question::App(app.exe, app.name)));
                    }
                }
            }
            Report::Sites(names) => {
                page.known_sites.replace(names);
            }
            Report::Has(which, true) => {
                // It may have been turned on again meanwhile.
                let u = self.settings().borrow().usage.clone();
                let off = match &which {
                    Details::Sites => !u.sites,
                    Details::Private => !u.private,
                    Details::Site(name) => u.excepted_sites.contains(name),
                };
                if off && self.settings_in_view().is_some() {
                    page.question.replace(Some(Question::Details(which)));
                }
            }
            Report::Has(_, false) => {}
            Report::Browsers(exes) => {
                page.browsers.replace(exes.iter().map(|e| browser_name(e)).collect());
            }
            Report::Deleted(true) => {
                self.dialogs.rings.forget();
                self.ask_all_figures();
            }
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
        self.fill_sites(u);
        let excepted_sites: Vec<_> = u.excepted_sites.iter().cloned().collect();
        let excepted_sites = if excepted_sites.is_empty() { "None".into() } else { excepted_sites.join(", ") };
        let browsers = page.browsers.borrow().join(", ");
        self.fill_rings(!page.trouble.get().is_empty());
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

    /// Saved ones and excepted ones, in order.
    fn site_list(&self) -> Vec<String> {
        let mut all = self.dialogs.usage.known_sites.borrow().clone();
        all.extend(self.settings().borrow().usage.excepted_sites.iter().cloned());
        all.sort();
        all.dedup();
        all
    }

    fn fill_sites(&self, u: &UsageSettings) {
        let rows = &self.dialogs.usage.site_rows;
        let all = self.site_list();
        while rows.row_count() > all.len() {
            rows.remove(all.len());
        }
        for (i, name) in all.iter().enumerate() {
            put(rows, i, AppEntry { name: name.as_str().into(), excepted: u.is_excepted_site(name) });
        }
    }

    fn except_site(&self, name: String, on: bool) {
        let mut is_new = false;
        self.change_usage(|u| {
            if on {
                is_new = u.excepted_sites.insert(name.clone());
            } else {
                u.excepted_sites.remove(&name);
            }
        });
        // "Cancel" takes the exception back, so an earlier one is not asked about.
        if is_new && self.dialogs.usage.known_sites.borrow().iter().any(|known| is_within(known, &name)) {
            self.dialogs.usage.question.replace(Some(Question::Details(Details::Site(name))));
            self.fill();
        }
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
        link::write_extension(&folder, true).ok()?;
        link::write_extension(&folder, false).ok()
    }

    pub fn copy(&self, which: i32, text: &str) {
        let d = &self.dialogs.usage;
        let Some(owner) = self.settings_in_view() else { return };
        if !clipboard::copy(owner, text) {
            return self.show_message("The clipboard is in use. Try again");
        }
        d.copied.set(which);
        let f = self.link(|a, ()| {
            a.dialogs.usage.copied.set(0);
            a.fill();
        });
        d.copied_end.start(TimerMode::SingleShot, Duration::from_secs(2), move || f(()));
        self.fill();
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

    fn connect_details(&self, l: &Live<'_>) {
        let page = &self.dialogs.usage;
        l.set_sites(page.site_rows.clone().into());
        let folder = self.browser_folder().map(|f| f.join("Extension").to_string_lossy().into_owned());
        l.set_extension_folder(folder.unwrap_or_default().into());
        l.on_set_save_sites(self.link(|a, on| a.save_details(Details::Sites, on)));
        l.on_set_save_private(self.link(|a, on| a.save_details(Details::Private, on)));
        let f = self.link(|a, ()| a.ask_usage(Ask::Sites));
        l.on_list_sites(move || f(()));
        let f = self.link(|a, (i, on): (i32, bool)| {
            let name = usize::try_from(i).ok().and_then(|i| a.site_list().get(i).cloned());
            if let Some(name) = name {
                a.except_site(name, on);
            }
        });
        l.on_except_site(move |i, on| f((i, on)));
        let f = self.link(|a, name: String| a.except_site(name, true));
        let refuse = self.link(|a, ()| a.show_message("That is not a site, such as example.com"));
        l.on_type_site(move |text| {
            match typed_site(&text).and_then(|s| typed_site(&link::plain_name(&s)?)) {
                Some(name) => f(name),
                None if text.trim().is_empty() => return false,
                None => {
                    refuse(());
                    return false;
                }
            }
            true
        });
        let f = self.link(|a, ()| {
            if a.write_extension().is_none() {
                a.show_message("The extension could not be written");
            }
        });
        l.on_look_for_browsers(move || f(()));
        let f = self.link(|a, ()| match a.write_extension() {
            Some(folder) => window::open_folder(&folder),
            None => a.show_message("The folder could not be opened"),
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
            None => "Nothing was read yet".into(),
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
        let f = self.link(|a, ()| a.ask_usage(Ask::Apps));
        l.on_list_apps(move || f(()));
        let f = self.link(|a, (i, on): (i32, bool)| {
            let Some(row) = usize::try_from(i).ok().and_then(|i| a.dialogs.usage.known.borrow().get(i).cloned())
            else {
                return;
            };
            a.change_usage(|u| u.except(&row.app.exe, on));
            a.ask_all_figures();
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
            (Question::App(exe, _), 1) => {
                self.ask_usage(Ask::ForgetApp(exe));
            }
            (Question::App(exe, _), 0) => {
                self.change_usage(|u| u.except(&exe, false));
                self.ask_all_figures();
            }
            (Question::Older(keep), 1) => {
                self.change_usage(|u| u.keep = keep);
                self.ask_usage(Ask::ForgetOlder(keep));
            }
            (Question::Ai, 1) => self.change_usage(|u| u.ai.on = true),
            (Question::All, 1) => self.ask_usage(Ask::DeleteAll),
            (Question::Allow(Details::Private), 1) => self.change_usage(|u| u.private = true),
            (Question::Allow(_), 1) => self.change_usage(|u| u.sites = true),
            (Question::Details(which), 1) => {
                self.ask_usage(Ask::ForgetDetails(which));
                self.ask_usage(Ask::Sites);
            }
            (Question::Details(Details::Site(name)), 0) => {
                self.change_usage(|u| {
                    u.excepted_sites.remove(&name);
                });
            }
            _ => {}
        }
        self.fill();
    }

    fn open_usage_folder(&self) {
        match self.usage().borrow().folder().filter(|dir| std::fs::create_dir_all(dir).is_ok()) {
            Some(folder) => window::open_folder(&folder),
            None => self.show_message("The folder could not be opened"),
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
