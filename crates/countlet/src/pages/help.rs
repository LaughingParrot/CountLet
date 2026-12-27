//! Help and feedback: the state of the components, and reports to the developer.

use super::{
    clip::Clip,
    questions::{Question, Questions},
    Page, Place,
};
use crate::{
    diag,
    lists::put,
    parts::{message::Speaker, saved::Saved, views::Views},
    signal::Me,
    vitals::is_off,
    win::{startup, shell},
    ComponentRow, Live, LogRow,
};
use countlet_core::{
    feedback::{address, whole, Crash, Here, Subject, GUIDE, PROJECT, SITE},
    glance::MOTTO,
    health::Component,
    log::Entry,
    private::Removed,
};
use slint::{SharedString, VecModel};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

pub const PRIVACY: &str = include_str!("../../../../PRIVACY.md");
pub const LICENCES: &str = "CountLet\n\
Copyright © 2026 Rushil Dharwal\n\n\
CountLet is free software under the GNU Affero General Public License, version 3. You may use, share, change and sell it.\n\n\
If you share it or a version of your own, or let others use your version over a network, keep the copyright notice, show “Based on CountLet by Rushil Dharwal”, say \
what you changed, and give everyone the source code under the same license:\n\
https://www.gnu.org/licenses/agpl-3.0.html\n\n\
The source code is on https://github.com/LaughingParrot/CountLet\n\n\
CountLet comes without any warranty, as far as the law allows.\n\n\
CountLet is built with libraries by other people. These keep their own licenses, which are in the third-party \
notices. The interface is made with Slint, which is used under the GNU General Public License, version 3. \
Section 13 of both licenses allows this combination.";

/// So many lines of the log are shown.
const MOST_LINES: usize = 500;

/// The button that copies the report.
const COPY_REPORT: i32 = 3;

pub struct HelpPage {
    me: Me<HelpPage>,
    saved: Rc<Saved>,
    questions: Rc<Questions>,
    clip: Rc<Clip>,
    views: Rc<Views>,
    speaker: Rc<dyn Speaker>,
    /// Not reported and not declined yet. The card may have been missed.
    pub crash: RefCell<Option<Crash>>,
    subject: RefCell<Option<Subject>>,
    typed: RefCell<String>,
    text: RefCell<String>,
    turn: Cell<i32>,
    removed: Cell<Removed>,
    rows: Rc<VecModel<ComponentRow>>,
    log: Rc<VecModel<LogRow>>,
    /// Only what went wrong is shown of it.
    only_problems: Cell<bool>,
}

fn kind_of(s: Option<&Subject>) -> i32 {
    match s {
        None => 0,
        Some(Subject::Problem(_) | Subject::Crash(_)) => 1,
        Some(Subject::Idea | Subject::Leaving(_)) => 2,
    }
}

impl HelpPage {
    pub fn new(
        saved: Rc<Saved>,
        questions: Rc<Questions>,
        clip: Rc<Clip>,
        views: Rc<Views>,
        speaker: Rc<dyn Speaker>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|me| HelpPage {
            me: Me::new(me),
            saved,
            questions,
            clip,
            views,
            speaker,
            crash: RefCell::new(None),
            subject: RefCell::new(None),
            typed: RefCell::default(),
            text: RefCell::default(),
            turn: Cell::new(0),
            removed: Cell::default(),
            rows: Rc::default(),
            log: Rc::default(),
            only_problems: Cell::new(false),
        })
    }

    // ---- Reports ----

    pub fn start_report(&self, subject: Option<Subject>) {
        let report = subject.as_ref().map(|s| {
            let known = diag::known();
            let here = Here { version: diag::VERSION, windows: &shell::version(), known: &known };
            s.report(&here, &diag::health(), &diag::entries())
        });
        let report = report.unwrap_or_default();
        self.typed.take();
        self.text.replace(report.text);
        self.removed.set(report.removed);
        self.turn.set(self.turn.get().wrapping_add(1));
        self.subject.replace(subject);
        self.views.fill();
    }

    /// Takes private details out of what is about to be shared. True if there was anything new to take out.
    fn clean_report(&self, typed: &str, text: &str) -> bool {
        let known = diag::known();
        let (typed, text) = (whole(typed, "", &known), whole("", text, &known));
        let removed = typed.removed + text.removed;
        self.typed.replace(typed.text);
        self.text.replace(text.text);
        if removed.is_empty() {
            return false;
        }
        self.removed.set(self.removed.get() + removed);
        self.turn.set(self.turn.get().wrapping_add(1));
        self.views.fill();
        true
    }

    fn copy_report(&self, typed: &str, text: &str) {
        self.clean_report(typed, text);
        let all = whole(&self.typed.borrow(), &self.text.borrow(), &diag::known()).text;
        self.clip.copy(COPY_REPORT, &all);
    }

    /// Opens the issue in the browser. After anything was taken out, the user looks at the text once more.
    fn send_report(&self, typed: &str, text: &str) {
        if self.clean_report(typed, text) {
            return;
        }
        let subject = self.subject.borrow().clone();
        let to = SITE.zip(subject).and_then(|(site, s)| address(site, &s, &self.typed.borrow(), &self.text.borrow()));
        if to.is_some_and(|a| shell::open(&a)) {
            self.start_report(None);
        } else {
            self.speaker.say("Couldn't open your browser");
        }
    }

    fn connect_reports(&self, l: &Live<'_>) {
        l.set_site_known(SITE.is_some());
        l.on_start_report(self.me.link(|p, kind| {
            p.start_report(match kind {
                1 => Some(match p.crash.borrow().clone() {
                    Some(c) => Subject::Crash(c),
                    None => Subject::Problem(diag::health().any()),
                }),
                2 => Some(Subject::Idea),
                _ => None,
            });
        }));
        let f = self.me.link(|p, (typed, text): (SharedString, SharedString)| p.copy_report(&typed, &text));
        l.on_copy_report(move |typed, text| f((typed, text)));
        let f = self.me.link(|p, (typed, text): (SharedString, SharedString)| p.send_report(&typed, &text));
        l.on_send_report(move |typed, text| f((typed, text)));
    }

    // ---- The log and the notices ----

    /// The newest first.
    fn read_log(&self) {
        let only = self.only_problems.get();
        let all = diag::entries().into_iter().rev().filter(|e| !only || e.what.is_problem()).take(MOST_LINES);
        let row = |e: Entry| LogRow { time: e.time.as_str().into(), text: e.what.words().into(), problem: e.what.is_problem() };
        self.log.set_vec(all.map(row).collect::<Vec<_>>());
    }

    fn open_page(&self, address: &str) {
        if !shell::open(address) {
            self.speaker.say("Couldn't open your browser");
        }
    }

    fn connect_files(&self, l: &Live<'_>) {
        l.on_open_log(self.me.call(|p| match diag::folder().filter(|f| f.is_dir()) {
            Some(folder) => shell::open_folder(&folder),
            None => p.speaker.say("Couldn't open the folder"),
        }));
        l.on_clear_log(self.me.call(|p| {
            let q = Question::new("Clear the diagnostic log?", "It can help to find the cause of a problem.", "Clear");
            p.questions.ask(q, p.me.call(|p| {
                p.speaker.say(if diag::clear() { "Diagnostic log cleared" } else { "Couldn't clear the diagnostic log" });
                p.read_log();
            }));
        }));
        l.on_read_log(self.me.link(|p, only| {
            p.only_problems.set(only);
            p.read_log();
        }));
        l.on_join(self.me.call(|p| p.open_page(GUIDE)));
        l.on_give_star(self.me.call(|p| p.open_page(PROJECT)));
        l.on_open_notices(self.me.call(|p| {
            let file = std::env::current_exe().ok().map(|e| e.with_file_name("THIRD-PARTY-NOTICES.txt"));
            if !file.filter(|f| f.is_file()).is_some_and(|f| shell::open(&f.to_string_lossy())) {
                p.speaker.say("The notices file isn't beside CountLet");
            }
        }));
    }
}

impl Page for HelpPage {
    fn connect(&self, l: &Live<'_>) {
        l.set_version(diag::VERSION.into());
        l.set_components(self.rows.clone().into());
        l.set_log(self.log.clone().into());
        l.set_motto(MOTTO.into());
        l.on_set_detailed_log(self.me.link(|p, on| p.saved.set(|s| s.diagnostics.detailed = on)));
        l.set_licences(LICENCES.into());
        l.set_privacy(readable(PRIVACY).into());
        l.on_look_at_health(self.me.call(|p| p.fill(&p.views)));
        l.on_set_notify_failures(self.me.link(|p, on| p.saved.set(|s| s.diagnostics.notify = on)));
        self.connect_reports(l);
        self.connect_files(l);
    }

    fn fill(&self, views: &Views) {
        let health = diag::health();
        let startup = startup::is_on();
        let s = self.saved.settings().borrow();
        for (i, c) in Component::ALL.into_iter().enumerate() {
            let (state, text) = match health.problem(c) {
                Some(p) => (2, p.title()),
                None if is_off(c, &s, startup) => (1, "Off"),
                None => (0, "Working"),
            };
            put(&self.rows, i, ComponentRow { name: c.name().into(), state, text: text.into() });
        }
        let (ok, summary) = health.summary();
        let removed = self.removed.get();
        let subject = self.subject.borrow();
        let warning = if self.typed.borrow().is_empty() { "This log contained personal information" } else { "This text contained personal information" };
        let gone = if removed.is_empty() { String::new() } else { format!("CountLet replaced {} with labels. Please check the text before you share it.", removed.text()) };
        views.each(|l| {
            l.set_health_ok(ok);
            l.set_health_text(summary.as_str().into());
            l.set_notify_failures(s.diagnostics.notify);
            l.set_detailed_log(s.diagnostics.detailed);
            l.set_report_typed(self.typed.borrow().as_str().into());
            l.set_report_text(self.text.borrow().as_str().into());
            l.set_report_warning(warning.into());
            l.set_report_removed(gone.as_str().into());
            l.set_report_turn(self.turn.get());
            l.set_report_kind(kind_of(subject.as_ref()));
        });
    }

    fn leave(&self, at: Place) {
        if at == Place::Settings {
            self.subject.take();
        }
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
}
