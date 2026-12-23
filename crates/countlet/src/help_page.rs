//! Help and feedback: reports, the state of the components, and the cards about failures and crashes.

use crate::{
    app::App,
    diag,
    dialogs::put,
    usage_page::Question,
    win::{clock, window},
    ComponentRow, Live, SettingsWindow,
};
use countlet_core::{
    feedback::{address, asks_about, whole, Crash, Here, Subject, SITE},
    health::{Component, Problem, Remedy},
    private::Removed,
    settings::Settings,
};
use slint::{SharedString, Timer, TimerMode, VecModel};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::Rc,
    time::Duration,
};

pub const PRIVACY: &str = include_str!("../../../PRIVACY.md");
pub const LICENCES: &str = "Countlet\n\
Copyright © 2026 Rushil Dharwal\n\n\
Countlet, including its code, icon, pictures and documents, is licensed under Creative Commons Attribution 4.0 \
International (CC BY 4.0). You may use, change and share it, also commercially, as long as you give credit.\n\n\
To give credit, include:\n\
•  “Countlet by Rushil Dharwal”\n\
•  a link to the license: https://creativecommons.org/licenses/by/4.0/\n\
•  a note about what you changed, if anything\n\n\
Countlet comes without any warranty, as far as the law allows.\n\n\
Countlet is built with libraries by other people. These keep their own licenses, which are in the third-party \
notices. The interface is made with Slint, which is used under the Slint Royalty-free Desktop, Mobile, and Web \
Applications License 2.0.";

/// The user has settled in by then.
const FIRST_LOOK: Duration = Duration::from_secs(4);
/// While something fills the screen, or another card is open.
const LATER: Duration = Duration::from_secs(30);
const FAILURE_TIME: Duration = Duration::from_secs(20);
/// Countlet may open while nobody is at the computer.
const CRASH_TIME: Duration = Duration::from_secs(600);
const HELP_PAGE: i32 = 8;
const SHORTCUTS_PAGE: i32 = 2;
const USAGE_PAGE: i32 = 4;

/// Something to tell on a card.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Note {
    Crash(Crash),
    Failure(Problem),
}

#[derive(Default)]
pub struct HelpPage {
    notes: RefCell<VecDeque<Note>>,
    look: Timer,
    /// Not reported and not declined yet. The card may have been missed.
    crash: RefCell<Option<Crash>>,
    subject: RefCell<Option<Subject>>,
    typed: RefCell<String>,
    text: RefCell<String>,
    turn: Cell<i32>,
    removed: Cell<Removed>,
    rows: Rc<VecModel<ComponentRow>>,
}

fn kind_of(s: Option<&Subject>) -> i32 {
    match s {
        None => 0,
        Some(Subject::Problem(_) | Subject::Crash(_)) => 1,
        Some(Subject::Idea) => 2,
        Some(Subject::Join) => 3,
    }
}

/// Whether the user has turned this part off, or does not use it.
fn is_off(c: Component, s: &Settings, startup: bool) -> bool {
    match c {
        Component::Widget | Component::Timer | Component::Tray | Component::Settings => false,
        Component::Sound => s.alert_sound.is_none(),
        Component::Shortcuts => s.shortcuts.values().all(Option::is_none),
        Component::Snapping => !(s.snap.title_bar || s.snap.taskbar),
        Component::Away => !s.away.on,
        Component::Usage => !s.usage.on,
        Component::Browsers => !s.usage.needs_browsers(),
        Component::Ai => !s.usage.ai.on,
        Component::Startup => !startup,
    }
}

impl App {
    // ---- Cards ----

    /// After Countlet has opened.
    pub fn greet(&self, last: Option<Crash>) {
        if let Some(c) = last {
            let now = clock::utc();
            let asks = asks_about(&c, self.settings().borrow().diagnostics.asked.as_ref(), now);
            if asks {
                self.settings().borrow_mut().diagnostics.asked = Some((c.mark(), now));
                self.save();
                self.dialogs.help.crash.replace(Some(c.clone()));
                self.dialogs.help.notes.borrow_mut().push_back(Note::Crash(c));
            } else {
                diag::forget_crash();
            }
        }
        self.failure_news();
    }

    pub fn failure_news(&self) {
        let new = diag::take_untold();
        if self.settings().borrow().diagnostics.notify {
            self.dialogs.help.notes.borrow_mut().extend(new.into_iter().map(Note::Failure));
        }
        self.tell_later(FIRST_LOOK);
        self.fill();
    }

    fn tell_later(&self, wait: Duration) {
        let help = &self.dialogs.help;
        if !help.notes.borrow().is_empty() {
            let f = self.link(|a, ()| a.tell_next());
            help.look.start(TimerMode::SingleShot, wait, move || f(()));
        }
    }

    fn tell_next(&self) {
        if self.is_card_open() || self.screen_is_full() {
            return self.tell_later(LATER);
        }
        let Some(note) = self.dialogs.help.notes.borrow_mut().pop_front() else { return };
        match note {
            Note::Failure(p) => {
                let does = if p.remedy() == Remedy::Report { "Report issue" } else { "Open Settings" };
                self.say("failure", [p.title(), p.detail(), "Dismiss", does], FAILURE_TIME, move |a, yes| {
                    if yes {
                        a.remedy(p);
                    }
                });
            }
            Note::Crash(c) => {
                let texts = [
                    "Countlet closed unexpectedly",
                    "A crash report is ready. Would you like to send it to the developer?",
                    "Don't send",
                    "Review report",
                ];
                self.say("crash", texts, CRASH_TIME, move |a, yes| {
                    diag::forget_crash();
                    a.dialogs.help.crash.take();
                    if yes {
                        a.open_page(HELP_PAGE);
                        a.start_report(Some(Subject::Crash(c.clone())));
                    }
                });
            }
        }
        self.tell_later(LATER);
    }

    fn remedy(&self, p: Problem) {
        match p.remedy() {
            Remedy::Report => {
                self.open_page(HELP_PAGE);
                self.start_report(Some(Subject::Problem(Some(p))));
            }
            Remedy::Shortcuts => self.open_page(SHORTCUTS_PAGE),
            Remedy::Usage => self.open_page(USAGE_PAGE),
        }
    }

    pub fn open_page(&self, page: i32) {
        self.open_settings();
        self.with_settings(|s: &SettingsWindow| s.set_page(page));
    }

    // ---- Reports ----

    fn start_report(&self, subject: Option<Subject>) {
        let help = &self.dialogs.help;
        let report = subject.as_ref().map(|s| {
            let known = diag::known();
            let here = Here { version: diag::VERSION, windows: &window::version(), known: &known };
            s.report(&here, &diag::health(), &diag::entries())
        });
        let report = report.unwrap_or_default();
        help.typed.take();
        help.text.replace(report.text);
        help.removed.set(report.removed);
        help.turn.set(help.turn.get().wrapping_add(1));
        help.subject.replace(subject);
        self.fill();
    }

    /// Takes private details out of what is about to be shared. True if there was anything new to take out.
    fn clean_report(&self, typed: &str, text: &str) -> bool {
        let help = &self.dialogs.help;
        let known = diag::known();
        let (typed, text) = (whole(typed, "", &known), whole("", text, &known));
        let removed = typed.removed + text.removed;
        help.typed.replace(typed.text);
        help.text.replace(text.text);
        if removed.is_empty() {
            return false;
        }
        help.removed.set(help.removed.get() + removed);
        help.turn.set(help.turn.get().wrapping_add(1));
        self.fill();
        true
    }

    fn copy_report(&self, typed: &str, text: &str) {
        self.clean_report(typed, text);
        let help = &self.dialogs.help;
        let all = whole(&help.typed.borrow(), &help.text.borrow(), &diag::known()).text;
        self.copy(3, &all);
    }

    /// Opens the issue in the browser. After anything was taken out, the user looks at the text once more.
    fn send_report(&self, typed: &str, text: &str) {
        if self.clean_report(typed, text) {
            return;
        }
        let help = &self.dialogs.help;
        let subject = help.subject.borrow().clone();
        let to = SITE.zip(subject).and_then(|(site, s)| address(site, &s, &help.typed.borrow(), &help.text.borrow()));
        if to.is_some_and(|a| window::open(&a)) {
            self.start_report(None);
        } else {
            self.show_message("Couldn't open your browser");
        }
    }

    // ---- The page ----

    pub fn fill_help(&self) {
        let help = &self.dialogs.help;
        let health = diag::health();
        let startup = crate::win::startup::is_on();
        let s = self.settings().borrow();
        for (i, c) in Component::ALL.into_iter().enumerate() {
            let (state, text) = match health.problem(c) {
                Some(p) => (2, p.title()),
                None if is_off(c, &s, startup) => (1, "Off"),
                None => (0, "Working"),
            };
            put(&help.rows, i, ComponentRow { name: c.name().into(), state, text: text.into() });
        }
        let (ok, summary) = health.summary();
        let removed = help.removed.get();
        let subject = help.subject.borrow();
        let warning = if help.typed.borrow().is_empty() { "This log contained personal information" } else { "This text contained personal information" };
        let gone = if removed.is_empty() { String::new() } else { format!("Countlet replaced {} with labels. Please check the text before you share it.", removed.text()) };
        self.each_live(|l| {
            l.set_health_ok(ok);
            l.set_health_text(summary.as_str().into());
            l.set_notify_failures(s.diagnostics.notify);
            l.set_report_typed(help.typed.borrow().as_str().into());
            l.set_report_text(help.text.borrow().as_str().into());
            l.set_report_warning(warning.into());
            l.set_report_removed(gone.as_str().into());
            l.set_report_turn(help.turn.get());
            l.set_report_kind(kind_of(subject.as_ref()));
        });
    }

    pub fn end_report(&self) {
        self.dialogs.help.subject.take();
    }

    pub fn clear_log(&self) {
        self.show_message(if diag::clear() { "Diagnostic log cleared" } else { "Couldn't clear the diagnostic log" });
    }

    pub fn connect_help(&self, l: &Live<'_>) {
        l.set_version(diag::VERSION.into());
        l.set_components(self.dialogs.help.rows.clone().into());
        l.set_site_known(SITE.is_some());
        l.set_licences(LICENCES.into());
        l.set_privacy(readable(PRIVACY).into());
        let f = self.link(|a, ()| a.fill_help());
        l.on_look_at_health(move || f(()));
        l.on_start_report(self.link(|a, kind| {
            a.start_report(match kind {
                1 => Some(match a.dialogs.help.crash.borrow().clone() {
                    Some(c) => Subject::Crash(c),
                    None => Subject::Problem(diag::health().any()),
                }),
                2 => Some(Subject::Idea),
                3 => Some(Subject::Join),
                _ => None,
            });
        }));
        let f = self.link(|a, (typed, text): (SharedString, SharedString)| a.copy_report(&typed, &text));
        l.on_copy_report(move |typed, text| f((typed, text)));
        let f = self.link(|a, (typed, text): (SharedString, SharedString)| a.send_report(&typed, &text));
        l.on_send_report(move |typed, text| f((typed, text)));
        let f = self.link(|a, ()| match diag::folder().filter(|f| f.is_dir()) {
            Some(folder) => window::open_folder(&folder),
            None => a.show_message("Couldn't open the folder"),
        });
        l.on_open_log(move || f(()));
        let f = self.link(|a, ()| a.ask_question(Question::Log));
        l.on_clear_log(move || f(()));
        let f = self.link(|a, ()| {
            let file = std::env::current_exe().ok().map(|e| e.with_file_name("THIRD-PARTY-NOTICES.txt"));
            if !file.filter(|f| f.is_file()).is_some_and(|f| window::open(&f.to_string_lossy())) {
                a.show_message("The notices file isn't beside Countlet");
            }
        });
        l.on_open_notices(move || f(()));
        l.on_set_notify_failures(self.link(|a, on| {
            a.settings().borrow_mut().diagnostics.notify = on;
            a.changed();
        }));
    }
}

/// The policy is one file for the project page and for here, where headings need no signs.
pub fn readable(text: &str) -> String {
    let line = |l: &str| l.trim_start_matches('#').trim_start().replace("**", "").replace('`', "").replace("- ", "•  ");
    text.lines().skip(1).map(line).collect::<Vec<_>>().join("\n").trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_policy_is_readable_without_signs() {
        let text = readable(PRIVACY);
        assert!(!text.contains('#') && !text.contains("**") && text.len() > 500);
        assert_eq!(readable("# T\n\n## A\n- **b** `c`"), "A\n•  b c");
    }

    #[test]
    fn unused_components_are_off() {
        let mut s = Settings::default();
        let off = |s: &Settings| Component::ALL.into_iter().filter(|c| is_off(*c, s, false)).count();
        let before = off(&s);
        s.alert_sound = None;
        assert_eq!(off(&s), before + 1);
        assert!(!is_off(Component::Startup, &s, true));
    }
}
