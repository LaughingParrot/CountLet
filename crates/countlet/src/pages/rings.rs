//! The rings of today and the usage report.

use super::{
    icons::Icons,
    lines::{self, Line, Opened, Sign, OTHER},
    Page, Place,
};
use crate::{
    lists::put_all,
    parts::views::Views,
    signal::Me,
    tracking::Tracking,
    usage::{
        figures::{AppTime, Figures, Reach, SiteTime},
        Report,
    },
    win::{clock::{self, text_at}, icons::Icon},
    Live, PageName, ReportBlock, ReportDay, ReportMark, ReportRow, SiteLine, UsageSlice,
};
use countlet_core::report::{length, percent, slice_at, slices, visits, Colours, TOP};
use slint::{Model, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

const NOT_RECORDED: i32 = OTHER + 1;
/// An app that was chosen in a ring is marked for so long.
const MARKED: Duration = Duration::from_secs(2);
/// The next question waits for the answer to the last one, but not for ever.
const PATIENCE: Duration = Duration::from_secs(10);
const TOP_SITES: usize = 3;
const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

pub struct RingsPage {
    me: Me<RingsPage>,
    tracking: Rc<Tracking>,
    views: Rc<Views>,
    colours: RefCell<Colours>,
    today: RefCell<Option<Figures>>,
    report: RefCell<Option<Figures>>,
    /// The mouse is on a ring.
    held: Cell<bool>,
    week: Cell<bool>,
    sites: Cell<bool>,
    opened: RefCell<Opened>,
    /// The keys of the lines in the list.
    keys: RefCell<Vec<String>>,
    /// The line that was chosen in a ring, and how often that has happened.
    marked: RefCell<Option<String>>,
    turn: Cell<i32>,
    unmark: Timer,
    /// Since when an answer is awaited.
    asked: Cell<Option<Instant>>,
    icons: Rc<Icons>,
    slices: Rc<VecModel<UsageSlice>>,
    rows: Rc<VecModel<ReportRow>>,
    blocks: Rc<VecModel<ReportBlock>>,
    marks: Rc<VecModel<ReportMark>>,
    days: Rc<VecModel<ReportDay>>,
}

fn site_lines(sites: &[SiteTime]) -> ModelRc<SiteLine> {
    let line = |s: &SiteTime| SiteLine { name: s.name.as_str().into(), time: length(s.ms).into() };
    ModelRc::new(VecModel::from(sites.iter().take(TOP_SITES).map(line).collect::<Vec<_>>()))
}

/// The colours of the first apps.
fn colours(colours: &mut Colours, apps: &[AppTime]) -> Vec<i32> {
    let names: Vec<_> = apps.iter().take(TOP).map(|a| a.key()).collect();
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    colours.of(&names).into_iter().map(|c| c as i32).collect()
}

/// The first apps, and one slice for all others.
fn slice_rows(f: &Figures, inks: &[i32]) -> Vec<UsageSlice> {
    let (top, rest) = f.apps.split_at(f.apps.len().min(TOP));
    struct Part {
        name: String,
        ink: i32,
        ms: i64,
        visits: u32,
        sites: ModelRc<SiteLine>,
    }
    let part = |a: &AppTime, ink| Part {
        name: a.app.name.clone(),
        ink,
        ms: a.ms,
        visits: a.visits,
        sites: site_lines(&a.sites),
    };
    let mut parts: Vec<_> = top.iter().zip(inks).map(|(a, ink)| part(a, *ink)).collect();
    match rest {
        [] => {}
        [a] => parts.push(part(a, OTHER)),
        _ => parts.push(Part {
            name: format!("Other ({} apps)", rest.len()),
            ink: OTHER,
            ms: rest.iter().map(|a| a.ms).sum(),
            visits: rest.iter().map(|a| a.visits).sum(),
            sites: ModelRc::default(),
        }),
    }
    let times = slices(&parts.iter().map(|p| p.ms).collect::<Vec<_>>());
    let counts = slices(&parts.iter().map(|p| p.visits.into()).collect::<Vec<_>>());
    let mut rows = Vec::new();
    for (i, p) in parts.into_iter().enumerate() {
        rows.push(UsageSlice {
            name: p.name.into(),
            colour: p.ink,
            time: length(p.ms).into(),
            visits: visits(p.visits).into(),
            share: percent(p.ms, f.ms).into(),
            visit_share: percent(p.visits.into(), f.visits.into()).into(),
            from: times[i].0,
            length: times[i].1,
            visits_from: counts[i].0,
            visits_length: counts[i].1,
            sites: p.sites,
        });
    }
    rows
}

/// Without `icons` there are only names.
fn report_rows(all: &[Line], icons: Option<&Icons>) -> Vec<ReportRow> {
    let longest = all.iter().filter(|l| l.level == 0).map(|l| l.ms).max().unwrap_or(0).max(1);
    let sign = |l: &Line| match (&l.sign, icons) {
        (Sign::App(exe), Some(icons)) => (icons.of(exe).unwrap_or_default(), first_letter(&l.name)),
        (Sign::Site, Some(_)) => (Default::default(), first_letter(&l.name)),
        _ => Default::default(),
    };
    let row = |l: &Line| ReportRow {
        icon: sign(l).0,
        letter: sign(l).1,
        site: l.sign == Sign::Site,
        name: l.name.as_str().into(),
        colour: l.colour,
        time: length(l.ms).into(),
        visits: l.visits.map(visits).unwrap_or_default().into(),
        part: (l.ms as f32 / longest as f32).min(1.0),
        level: l.level,
        opens: l.opens,
        open: l.open,
        unnamed: l.unnamed,
    };
    all.iter().map(row).collect()
}

pub fn first_letter(name: &str) -> SharedString {
    name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default().into()
}

fn blocks(f: &Figures, inks: &[i32]) -> Vec<ReportBlock> {
    let t = &f.timeline;
    let at = |part: f32| t.start + (f64::from(part) * (t.stop - t.start) as f64) as i64;
    let block = |b: &countlet_core::report::Block| {
        let (name, colour) = match b.app {
            Some(a) => (f.apps[a].app.name.as_str(), inks.get(a).copied().unwrap_or(OTHER)),
            None => ("No data", NOT_RECORDED),
        };
        let (from, to) = (text_at(at(b.from)), text_at(at(b.to)));
        let text = if from == to { format!("{name}, {from}") } else { format!("{name}, {from} to {to}") };
        ReportBlock { from: b.from, to: b.to, colour, text: text.into() }
    };
    t.blocks.iter().map(block).collect()
}

fn marks(f: &Figures) -> Vec<ReportMark> {
    let mark = |(from, ms): &(f32, i64)| ReportMark { from: *from, text: text_at(*ms).replace(":00", "").into() };
    f.timeline.marks.iter().map(mark).collect()
}

fn days(f: &Figures) -> Vec<ReportDay> {
    let most = f.days.iter().map(|d| d.1).max().unwrap_or(0).max(1);
    let day = |(start, ms): &(i64, i64)| {
        let name = clock::local(*start).map_or("", |t| DAYS[usize::from(t.wDayOfWeek) % 7]);
        ReportDay { name: name.into(), part: *ms as f32 / most as f32, text: format!("{name}, {}", length(*ms)).into() }
    };
    f.days.iter().map(day).collect()
}

impl RingsPage {
    pub fn new(tracking: Rc<Tracking>, views: Rc<Views>, icons: Rc<Icons>) -> Rc<Self> {
        Rc::new_cyclic(|me| RingsPage {
            me: Me::new(me),
            tracking,
            views,
            colours: RefCell::default(),
            today: RefCell::new(None),
            report: RefCell::new(None),
            held: Cell::new(false),
            week: Cell::new(false),
            sites: Cell::new(false),
            opened: RefCell::default(),
            keys: RefCell::default(),
            marked: RefCell::default(),
            turn: Cell::new(0),
            unmark: Timer::default(),
            icons,
            asked: Cell::new(None),
            slices: Rc::default(),
            rows: Rc::default(),
            blocks: Rc::default(),
            marks: Rc::default(),
            days: Rc::default(),
        })
    }

    fn reach(&self) -> Reach {
        if self.week.get() {
            Reach::Week
        } else {
            Reach::Today
        }
    }

    /// After something was changed or deleted.
    pub fn ask_again(&self) {
        self.tracking.ask_figures(Reach::Today);
        if self.week.get() {
            self.tracking.ask_figures(Reach::Week);
        }
    }

    /// Asked again and again while a window shows it. Costs nothing while nobody can see it.
    fn refresh(&self, reach: Reach) {
        let waits = self.asked.get().is_some_and(|t| t.elapsed() < PATIENCE);
        if !waits && !self.views.hidden() {
            self.asked.set(Some(Instant::now()));
            self.tracking.ask_figures(reach);
        }
    }

    fn turn_line(&self, i: i32) {
        let key = usize::try_from(i).ok().and_then(|i| self.keys.borrow().get(i).cloned());
        if let Some(key) = key {
            self.opened.borrow_mut().turn(&key);
            self.views.fill();
        }
    }

    /// Opens the report at the app of a slice, or as it was left.
    fn open_at(&self, slice: i32) {
        let found = {
            let today = self.today.borrow();
            let slice = usize::try_from(slice).ok();
            today.as_ref().zip(slice).and_then(|(f, i)| lines::reveal(f, i, &mut self.opened.borrow_mut()))
        };
        if let Some(key) = found {
            self.week.set(false);
            self.sites.set(false);
            self.report.replace(self.today.borrow().clone());
            self.marked.replace(Some(key));
            self.turn.set(self.turn.get().wrapping_add(1));
            self.unmark.start(TimerMode::SingleShot, MARKED, self.me.call(|p| {
                p.marked.take();
                p.views.fill();
            }));
        }
        self.views.open_page(PageName::Report);
        self.views.fill();
    }

    pub fn take_icons(&self, found: Vec<(String, Option<Icon>)>) {
        self.icons.take(found);
        self.views.fill();
    }

    fn hold(&self, on: bool) {
        if self.held.replace(on) && !on {
            self.views.fill();
        }
    }

    fn choose_week(&self, week: bool) {
        if self.week.replace(week) != week {
            self.report.take();
            if !week {
                self.report.replace(self.today.borrow().clone());
            }
            self.views.fill();
            self.tracking.ask_figures(self.reach());
        }
    }
}

impl Page for RingsPage {
    fn connect(&self, l: &Live<'_>) {
        l.set_usage_slices(self.slices.clone().into());
        l.set_report_rows(self.rows.clone().into());
        l.set_report_blocks(self.blocks.clone().into());
        l.set_report_marks(self.marks.clone().into());
        l.set_report_days(self.days.clone().into());
        l.on_hold_usage(self.me.link(RingsPage::hold));
        let rows = self.slices.clone();
        l.on_slice_under(move |by_visits, x, y, inner, outer| {
            let place = |s: UsageSlice| if by_visits { (s.visits_from, s.visits_length) } else { (s.from, s.length) };
            let all: Vec<_> = rows.iter().map(place).collect();
            slice_at(&all, x, y, inner, outer).map_or(-1, |i| i as i32)
        });
        l.on_open_report(self.me.link(RingsPage::open_at));
        l.on_look_at_report(self.me.call(|p| p.refresh(p.reach())));
        l.on_look_at_rings(self.me.call(|p| p.refresh(Reach::Today)));
        l.on_turn_report_line(self.me.link(RingsPage::turn_line));
        l.on_show_report_icons(self.me.link(|p, on| p.tracking.change(|u| u.icons = on)));
        l.on_choose_report_week(self.me.link(RingsPage::choose_week));
        l.on_choose_report_sites(self.me.link(|p, sites| {
            p.sites.set(sites);
            p.views.fill();
        }));
    }

    fn fill(&self, views: &Views) {
        let trouble = !self.tracking.known.trouble.get().is_empty();
        let cannot = "Couldn't load your usage";
        if !self.held.get() {
            let today = self.today.borrow();
            let f = today.as_ref().filter(|_| !trouble);
            let mut rows = f.map_or(Vec::new(), |f| slice_rows(f, &colours(&mut self.colours.borrow_mut(), &f.apps)));
            for (new, old) in rows.iter_mut().zip(self.slices.iter()) {
                // The same lines in a new list would be drawn again.
                if new.sites.iter().eq(old.sites.iter()) {
                    new.sites = old.sites;
                }
            }
            put_all(&self.slices, rows);
            let (total, count) = f.map_or(("–".into(), "–".into()), |f| (length(f.ms), f.visits.to_string()));
            let empty = if trouble { cannot } else if f.is_some() { "No usage recorded today" } else { "" };
            views.each(|l| {
                l.set_usage_total(total.as_str().into());
                l.set_usage_visits(count.as_str().into());
                l.set_usage_empty(empty.into());
            });
        }
        let report = self.report.borrow();
        let Some(f) = report.as_ref().filter(|_| !trouble) else {
            put_all(&self.rows, Vec::new());
            put_all(&self.blocks, Vec::new());
            put_all(&self.marks, Vec::new());
            put_all(&self.days, Vec::new());
            return views.each(|l| {
                l.set_report_week(self.week.get());
                l.set_report_sites(self.sites.get());
                l.set_report_time("–".into());
                l.set_report_visits("–".into());
                l.set_report_longest("–".into());
                l.set_report_empty(if trouble { cannot } else { "" }.into());
                l.set_report_no_sites("".into());
            });
        };
        let inks = colours(&mut self.colours.borrow_mut(), &f.apps);
        let opened = self.opened.borrow();
        let all = if self.sites.get() { lines::sites(f, &opened) } else { lines::apps(f, &inks, &opened) };
        let marked = self.marked.borrow().as_ref().and_then(|key| all.iter().position(|l| l.key == *key));
        let with_icons = self.tracking.shows_icons();
        if with_icons && views.settings.borrow().as_ref().is_some_and(|s| s.get_page() == PageName::Report) {
            let is_shown = |a: &&AppTime| all.iter().any(|l| matches!(&l.sign, Sign::App(exe) if *exe == a.app.exe));
            self.icons.want(f.apps.iter().filter(is_shown).map(|a| &a.app));
        }
        put_all(&self.rows, report_rows(&all, with_icons.then_some(&self.icons)));
        self.keys.replace(all.into_iter().map(|l| l.key).collect());
        put_all(&self.blocks, blocks(f, &inks));
        put_all(&self.marks, marks(f));
        put_all(&self.days, days(f));
        let on = self.tracking.is_on();
        let empty = match (on, self.week.get()) {
            (_, false) if f.ms > 0 && f.timeline.blocks.is_empty() => "Visits were too short to show on the timeline.",
            (false, _) => "No usage recorded. Usage tracking is off.",
            (true, false) => "No usage recorded today",
            (true, true) => "No usage recorded in the last 7 days",
        };
        views.each(|l| {
            l.set_report_week(self.week.get());
            l.set_report_sites(self.sites.get());
            l.set_report_time(length(f.ms).into());
            l.set_report_visits(f.visits.to_string().into());
            l.set_report_longest(length(f.longest).into());
            l.set_report_empty(empty.into());
            l.set_report_icons(with_icons);
            l.set_report_no_sites("No websites recorded.".into());
            l.set_report_marked(marked.map_or(-1, |i| i as i32));
            l.set_marked_turn(self.turn.get());
        });
    }

    fn news(&self, r: &Report) {
        match r {
            Report::Figures(f) => {
                self.asked.set(None);
                if f.reach == self.reach() {
                    self.report.replace(Some(Figures::clone(f)));
                }
                if f.reach == Reach::Today {
                    self.today.replace(Some(Figures::clone(f)));
                }
            }
            Report::Deleted(true) => {
                // What was deleted must not stay in sight.
                self.today.take();
                self.report.take();
                self.ask_again();
            }
            _ => {}
        }
    }

    fn leave(&self, at: Place) {
        self.held.set(false);
        if at == Place::Settings {
            self.icons.forget();
        }
    }
}

/// Shows these figures in a window that is only drawn.
#[cfg(test)]
pub fn show_example(l: &Live<'_>, f: &Figures, sites: bool) {
    let inks = colours(&mut Colours::default(), &f.apps);
    l.set_usage_slices(ModelRc::new(VecModel::from(slice_rows(f, &inks))));
    l.set_usage_total(length(f.ms).into());
    l.set_usage_visits(f.visits.to_string().into());
    let mut opened = Opened::default();
    let all = if sites {
        lines::sites(f, &opened)
    } else {
        // The first browser is open.
        let browser = f.apps.iter().position(AppTime::has_details);
        browser.and_then(|i| lines::reveal(f, i, &mut opened));
        lines::apps(f, &inks, &opened)
    };
    l.set_report_rows(ModelRc::new(VecModel::from(report_rows(&all, Some(&Icons::default())))));
    l.set_report_marked(-1);
    l.set_report_blocks(ModelRc::new(VecModel::from(blocks(f, &inks))));
    l.set_report_marks(ModelRc::new(VecModel::from(marks(f))));
    l.set_report_time(length(f.ms).into());
    l.set_report_visits(f.visits.to_string().into());
    l.set_report_longest(length(f.longest).into());
    l.set_report_sites(sites);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usage::store::KnownApp;

    fn figures(apps: &[(&str, i64, u32)]) -> Figures {
        let app = |(name, minutes, visits): &(&str, i64, u32)| AppTime {
            app: KnownApp { exe: format!("{name}.exe"), name: (*name).into() },
            ms: minutes * 60_000,
            visits: *visits,
            sites: Vec::new(),
            pages: Vec::new(),
            private: None,
            unnamed: false,
        };
        let apps: Vec<_> = apps.iter().map(app).collect();
        Figures {
            ms: apps.iter().map(|a| a.ms).sum(),
            visits: apps.iter().map(|a| a.visits).sum(),
            apps,
            ..Figures::new(Reach::Today, &Reach::Today.days(), Default::default(), &Default::default())
        }
    }

    #[test]
    fn five_apps_and_the_rest() {
        let many = figures(&[("a", 50, 1), ("b", 20, 5), ("c", 10, 1), ("d", 9, 1), ("e", 6, 1), ("f", 3, 1), ("g", 2, 2)]);
        let rows = slice_rows(&many, &[4, 3, 2, 1, 0]);
        assert_eq!(rows.len(), 6);
        assert_eq!((rows[1].name.as_str(), rows[1].colour, rows[1].share.as_str()), ("b", 3, "20%"));
        let last = &rows[5];
        assert_eq!((last.name.as_str(), last.colour, last.time.as_str(), last.visits.as_str()), ("Other (2 apps)", OTHER, "5 min", "3 visits"));
        assert!((last.visits_from + last.visits_length - 1.0).abs() < 1e-5);
        // A single one more is called by its name.
        let six = figures(&[("a", 9, 1), ("b", 8, 5), ("c", 7, 1), ("d", 6, 1), ("e", 5, 1), ("f", 3, 1)]);
        assert_eq!(slice_rows(&six, &[0, 1, 2, 3, 4])[5].name, "f");
        assert!(slice_rows(&figures(&[]), &[]).is_empty());
    }

    #[test]
    fn only_differences_reach_the_window() {
        let model = VecModel::from(vec![1, 2, 3]);
        put_all(&model, vec![1, 5]);
        assert_eq!(model.iter().collect::<Vec<_>>(), [1, 5]);
        put_all(&model, vec![4, 5, 6]);
        assert_eq!(model.iter().collect::<Vec<_>>(), [4, 5, 6]);
    }
}
