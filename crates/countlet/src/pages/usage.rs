//! The usage tracking page, and the switch in the quick panel.

use super::{
    clip::Clip,
    connect_pauses, pause_length, pause_until,
    questions::{Question, Questions},
    Page,
};
use crate::{
    ai,
    lists::at,
    parts::{message::Speaker, saved::Saved, views::Views},
    signal::Me,
    tracking::Tracking,
    usage::{figures::Reach, store::Details, Ask, Report},
    win::{clock, window},
    Live,
};
use countlet_core::{
    mcp,
    settings::{Keep, Unit, MAX_AWAY_MINS, MAX_KEEP},
    status::{paused_text, recorded_text},
};
use std::{cell::RefCell, rc::Rc};

const UNITS: [Unit; 3] = [Unit::Days, Unit::Months, Unit::Years];
/// The buttons that copy something.
const COPY_FOLDER: i32 = 1;
const COPY_SETUP: i32 = 2;

pub struct UsagePage {
    me: Me<UsagePage>,
    saved: Rc<Saved>,
    tracking: Rc<Tracking>,
    questions: Rc<Questions>,
    clip: Rc<Clip>,
    views: Rc<Views>,
    speaker: Rc<dyn Speaker>,
    today: RefCell<String>,
    /// When an AI app last read something, in words.
    ai_read: RefCell<String>,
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
    format!("{day} at {}", clock::text_at(ms))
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

fn allow(which: &Details) -> Question {
    match which {
        Details::Private => Question::new(
            "Track private browsing time?",
            "CountLet records when a private window is in use, but never what is in it.",
            "Track",
        ),
        Details::Sites => Question::new(
            "Save visited websites?",
            "Website names can reveal details about your health, finances, beliefs and relationships.",
            "Save websites",
        ),
    }
}

/// About what an option saved that was just turned off.
fn delete_details(which: &Details) -> Question {
    let (title, what) = match which {
        Details::Sites => ("Delete saved websites?", "websites"),
        Details::Private => ("Delete saved private browsing time?", "private browsing time"),
    };
    let detail = format!("CountLet no longer saves {what}. You can also delete what it saved before.");
    Question::new(title, &detail, "Delete").or("Keep")
}

impl UsagePage {
    pub fn new(
        saved: Rc<Saved>,
        tracking: Rc<Tracking>,
        questions: Rc<Questions>,
        clip: Rc<Clip>,
        views: Rc<Views>,
        speaker: Rc<dyn Speaker>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|me| UsagePage {
            me: Me::new(me),
            saved,
            tracking,
            questions,
            clip,
            views,
            speaker,
            today: RefCell::default(),
            ai_read: RefCell::default(),
        })
    }

    /// Asks first, and changes something only after a yes.
    fn ask(&self, q: Question, yes: impl Fn(&Tracking) + 'static) {
        self.questions.ask(q, self.me.call(move |p| yes(&p.tracking)));
    }

    fn connect_recording(&self, l: &Live<'_>) {
        l.on_set_usage(self.me.link(|p, on| {
            p.tracking.known.trouble.set("");
            p.tracking.change(|u| (u.on, u.paused_until) = (on, None));
            p.tracking.ask_figures(Reach::Today);
        }));
        l.on_look_at_usage(self.me.call(|p| {
            if p.tracking.known.apps.borrow().is_empty() {
                p.tracking.ask(Ask::Apps);
            }
        }));
        l.on_pause_usage(self.me.link(|p, how| p.tracking.change(|u| u.paused_until = pause_until(how))));
        let f = self.me.link(|p, long| {
            if let Some(ms) = pause_length(long) {
                p.tracking.change(|u| u.paused_until = Some(clock::utc() + ms));
            }
        });
        l.on_pause_usage_for(move |h, m| f((h, m)));
        connect_pauses(l);
        l.on_set_away(self.me.link(|p, n: i32| {
            p.tracking.change(|u| u.away_mins = n.clamp(1, MAX_AWAY_MINS.into()) as u8);
        }));
    }

    // ---- What is kept ----

    fn connect_data(&self, l: &Live<'_>) {
        let f = self.me.link(UsagePage::set_keep);
        l.on_set_keep(move |n, unit| f((n, unit)));
        l.on_open_usage_folder(self.me.call(UsagePage::open_folder));
        l.on_delete_usage(self.me.call(|p| {
            let q = Question::new("Delete all usage data?", "This can't be undone.", "Delete");
            p.ask(q, |t| t.ask(Ask::DeleteAll));
        }));
    }

    fn set_keep(&self, (n, unit): (i32, i32)) {
        let n = n.clamp(1, MAX_KEEP.into()) as u16;
        let keep = at(&UNITS, unit).map_or(Keep::Forever, |unit| Keep::For(n, unit));
        if !keep.is_shorter_than(self.saved.settings().borrow().usage.keep) {
            return self.tracking.change(|u| u.keep = keep);
        }
        let detail = format!("Everything older than {} will be deleted permanently.", keep.text());
        self.ask(Question::new("Delete older data now?", &detail, "Delete"), move |t| {
            t.change(|u| u.keep = keep);
            t.ask(Ask::ForgetOlder(keep));
        });
    }

    fn open_folder(&self) {
        match self.tracking.folder().filter(|dir| std::fs::create_dir_all(dir).is_ok()) {
            Some(folder) => window::open_folder(&folder),
            None => self.speaker.say("Couldn't open the folder"),
        }
    }

    // ---- Websites and private windows ----

    fn connect_details(&self, l: &Live<'_>) {
        // Shown without the user name, for whoever shares a picture of this window. Copying gives the real path.
        l.set_extension_folder(r"%LOCALAPPDATA%\CountLet\Browser\Extension".into());
        l.on_set_save_sites(self.me.link(|p, on| p.save_details(Details::Sites, on)));
        l.on_set_save_private(self.me.link(|p, on| p.save_details(Details::Private, on)));
        l.on_look_for_browsers(self.me.call(|p| {
            if p.tracking.write_extension().is_none() {
                p.speaker.say("Couldn't save the browser extension");
            }
        }));
        l.on_open_extension_folder(self.me.call(|p| match p.tracking.write_extension() {
            Some(folder) => window::open_folder(&folder),
            None => p.speaker.say("Couldn't open the folder"),
        }));
        l.on_copy(self.me.link(|p, which| match which {
            COPY_SETUP => {
                let exe = std::env::current_exe().unwrap_or_default();
                p.clip.copy(COPY_SETUP, &mcp::setup(&exe.to_string_lossy()));
            }
            COPY_FOLDER => {
                let folder = p.tracking.browser_folder().map(|f| f.join("Extension")).unwrap_or_default();
                p.clip.copy(COPY_FOLDER, &folder.to_string_lossy());
            }
            _ => {}
        }));
    }

    fn save_details(&self, which: Details, on: bool) {
        let private = which == Details::Private;
        if on {
            return self.ask(allow(&which), move |t| {
                t.change(|u| if private { u.private = true } else { u.sites = true });
            });
        }
        self.tracking.change(|u| {
            // Saving it again later must not share it silently.
            if private {
                (u.private, u.ai.private) = (false, false);
            } else {
                (u.sites, u.ai.sites) = (false, false);
            }
        });
        self.tracking.ask(Ask::Has(which));
    }

    /// Something is still saved of an option that was turned off. It may have been turned on again meanwhile.
    fn offer_to_delete(&self, which: &Details) {
        let off = {
            let u = &self.saved.settings().borrow().usage;
            match which {
                Details::Sites => !u.sites,
                Details::Private => !u.private,
            }
        };
        if off && self.views.settings_in_view().is_some() {
            let details = which.clone();
            self.ask(delete_details(which), move |t| {
                t.ask(Ask::ForgetDetails(details.clone()));
                t.ask(Ask::Sites);
            });
        }
    }

    // ---- AI apps ----

    fn connect_ai(&self, l: &Live<'_>) {
        l.on_look_at_ai(self.me.call(UsagePage::look_at_ai));
        l.on_set_ai(self.me.link(|p, on: bool| {
            if !on {
                return p.tracking.change(|u| u.ai.on = false);
            }
            let detail = "Most AI apps process data online, so what they read leaves this computer.";
            p.ask(Question::new("Let AI apps read your usage?", detail, "Allow"), |t| t.change(|u| u.ai.on = true));
        }));
        l.on_set_ai_sites(self.me.link(|p, on| p.tracking.change(|u| u.ai.sites = on && u.sites)));
        l.on_set_ai_private(self.me.link(|p, on| p.tracking.change(|u| u.ai.private = on && u.private)));
    }

    fn look_at_ai(&self) {
        let last = self.tracking.folder().and_then(|f| ai::last_read(&f.join("usage.db")));
        let text = match last {
            Some(t) => format!("Last read: {}", when(t, clock::day_start())),
            None => "No AI app has read your usage yet".into(),
        };
        if self.ai_read.replace(text.clone()) != text {
            self.views.fill();
        }
    }
}

impl Page for UsagePage {
    fn connect(&self, l: &Live<'_>) {
        self.connect_recording(l);
        self.connect_data(l);
        self.connect_details(l);
        self.connect_ai(l);
    }

    fn fill(&self, views: &Views) {
        let s = self.saved.settings().borrow();
        let (u, known) = (&s.usage, &self.tracking.known);
        let left = u.paused_until.map_or(0, |until| (until - clock::utc()).max(0)) as u64;
        let paused = if u.on && left > 0 { paused_text(left / 1000, clock::secs_of_day()) } else { String::new() };
        let browsers = known.browsers.borrow().iter().map(|exe| browser_name(exe)).collect::<Vec<_>>().join(", ");
        let (count, unit) = match u.keep {
            Keep::For(n, unit) => (n.into(), UNITS.iter().position(|x| *x == unit).unwrap_or(0) as i32),
            Keep::Forever => (1, UNITS.len() as i32),
        };
        views.each(|l| {
            l.set_usage_on(u.on);
            l.set_usage_paused(paused.as_str().into());
            l.set_usage_today(self.today.borrow().as_str().into());
            l.set_usage_trouble(known.trouble.get().into());
            l.set_away_mins(u.away_mins.into());
            l.set_save_sites(u.sites);
            l.set_save_private(u.private);
            l.set_browsers(browsers.as_str().into());
            l.set_ai_on(u.ai.on);
            l.set_ai_sites(u.ai.sites);
            l.set_ai_private(u.ai.private);
            l.set_ai_read(self.ai_read.borrow().as_str().into());
            l.set_keep_count(count);
            l.set_keep_unit(unit);
        });
    }

    fn news(&self, r: &Report) {
        match r {
            Report::Figures(f) if f.reach == Reach::Today => {
                self.today.replace(recorded_text(f.ms, f.visits));
            }
            Report::Has(which, true) => self.offer_to_delete(which),
            Report::Deleted(false) => self.speaker.say("Couldn't delete the usage data"),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{super::HOUR, *};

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
