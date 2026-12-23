//! The editor for what is never recorded.

use super::{
    questions::{Question, Questions},
    rings::RingsPage,
    Page,
};
use crate::{
    diag,
    lists::put_all,
    parts::{saved::Saved, views::Views},
    signal::Me,
    tracking::Tracking,
    usage::{Ask, Report},
    win::link,
    AppEntry, Live,
};
use countlet_core::{
    browser::typed_site,
    health::Problem,
    rules::{Kind, Look, Rules},
};
use slint::{Model, SharedString, VecModel};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    rc::Rc,
};

/// Apps, then websites.
pub type Both = [Rules; 2];

pub struct RulesPage {
    me: Me<RulesPage>,
    saved: Rc<Saved>,
    tracking: Rc<Tracking>,
    questions: Rc<Questions>,
    rings: Rc<RingsPage>,
    views: Rc<Views>,
    apps: Rc<VecModel<AppEntry>>,
    sites: Rc<VecModel<AppEntry>>,
    /// As they are being edited.
    draft: RefCell<Option<Both>>,
    /// What was saved before the last change, until it is known whether earlier data matches.
    before: RefCell<Option<Both>>,
    /// Closes the editor each time it changes.
    turn: Cell<i32>,
    faulty: Rc<VecModel<i32>>,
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

pub fn both(apps: &str, sites: &str) -> Both {
    let sites = Rules::new(Kind::Sites, sites).with_plain_names(|name| typed_site(&link::plain_name(name)?));
    [Rules::new(Kind::Apps, apps), sites]
}

/// The first reason why these cannot be saved.
fn fault(rules: &Both, shown: usize) -> String {
    let of = |i: usize| rules[i].faults().into_iter().next().map(|f| (i, f));
    match of(shown).or_else(|| of(1 - shown)) {
        None => String::new(),
        Some((i, (line, why))) if i == shown => format!("Line {line}: {why}. Fix it to save."),
        Some((i, (line, why))) => format!("{}, line {line}: {why}. Fix it to save.", ["Apps", "Websites"][i]),
    }
}

/// "3 websites", "1 app and 2 websites" or nothing.
fn amount(apps: usize, sites: usize) -> String {
    let some = |n: usize, name: &str| (n > 0).then(|| format!("{n} {name}{}", if n == 1 { "" } else { "s" }));
    let parts: Vec<_> = [some(apps, "app"), some(sites, "website")].into_iter().flatten().collect();
    parts.join(" and ")
}

/// The whole text with only the lines of some kinds. The others are empty, so every line keeps its place.
fn layer(rules: &Rules, looks: &[Look]) -> SharedString {
    let keep = |(line, l): (&str, &countlet_core::rules::Line)| if looks.contains(&l.look) { line.to_owned() } else { String::new() };
    rules.text().split('\n').zip(rules.lines()).map(keep).collect::<Vec<_>>().join("\n").into()
}

/// Shows what is known about the text in the editor.
pub fn draw(l: &Live<'_>, rules: &Both, shown: usize, matches: &str, faulty: &Rc<VecModel<i32>>) {
    let r = &rules[shown];
    let lines: Vec<i32> = r.faults().iter().map(|(line, _)| *line as i32).collect();
    if !faulty.iter().eq(lines.iter().copied()) {
        faulty.set_vec(lines);
    }
    let numbers: Vec<_> = (1..=r.text().split('\n').count()).map(|n| n.to_string()).collect();
    l.set_rules_numbers(numbers.join("\n").into());
    l.set_rules_names(layer(r, &[Look::Name]));
    l.set_rules_notes(layer(r, &[Look::Note]));
    l.set_rules_wildcards(layer(r, &[Look::Wildcard]));
    l.set_rules_expressions(layer(r, &[Look::Regex]));
    l.set_rules_faulty(faulty.clone().into());
    l.set_rules_fault(fault(rules, shown).into());
    l.set_rules_matches(matches.into());
}

impl RulesPage {
    pub fn new(
        saved: Rc<Saved>,
        tracking: Rc<Tracking>,
        questions: Rc<Questions>,
        rings: Rc<RingsPage>,
        views: Rc<Views>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|me| RulesPage {
            me: Me::new(me),
            saved,
            tracking,
            questions,
            rings,
            views,
            apps: Rc::default(),
            sites: Rc::default(),
            draft: RefCell::new(None),
            before: RefCell::new(None),
            turn: Cell::new(0),
            faulty: Rc::default(),
        })
    }

    /// The names that were recorded and match, apps in lower case.
    fn recorded(&self, matches: impl Fn(Kind, &str) -> bool) -> [BTreeSet<String>; 2] {
        let known = &self.tracking.known;
        let (apps, sites) = (known.apps.borrow(), known.sites.borrow());
        let apps = apps.iter().filter(|r| r.recorded && matches(Kind::Apps, &r.app.exe));
        let sites = sites.iter().filter(|s| matches(Kind::Sites, s));
        [apps.map(|r| r.app.exe.to_lowercase()).collect(), sites.cloned().collect()]
    }

    fn check(&self, kind: i32, apps: &str, sites: &str) {
        let shown = usize::from(kind == 1);
        let rules = both(apps, sites);
        let found = self.recorded(|k, name| rules[usize::from(k == Kind::Sites)].matches(name));
        let n = found[shown].len();
        let matches = match (n, shown) {
            (0, _) => "These rules don't match anything you have recorded.".into(),
            (n, 0) => format!("These rules match {} you have already recorded.", amount(n, 0)),
            (n, _) => format!("These rules match {} you have already recorded.", amount(0, n)),
        };
        self.views.each(|l| draw(l, &rules, shown, &matches, &self.faulty));
        self.draft.replace(Some(rules));
        self.fill_lists();
    }

    /// The apps and websites from which rules can be added.
    fn fill_lists(&self) {
        let draft = self.draft.borrow();
        let Some([apps, sites]) = draft.as_ref() else { return };
        let known = &self.tracking.known;
        let entry = |name: &str, file: &str, excepted| AppEntry { name: name.into(), file: file.into(), excepted };
        let rows = known.apps.borrow().iter().map(|r| entry(&r.app.name, &r.app.exe, apps.matches(&r.app.exe))).collect();
        put_all(&self.apps, rows);
        put_all(&self.sites, known.sites.borrow().iter().map(|s| entry(s, "", sites.matches(s))).collect());
    }

    fn add(&self, kind: i32, i: i32, text: &str) -> SharedString {
        let known = &self.tracking.known;
        let i = usize::try_from(i).unwrap_or(usize::MAX);
        let (kind, name) = if kind == 1 {
            (Kind::Sites, known.sites.borrow().get(i).cloned())
        } else {
            (Kind::Apps, known.apps.borrow().get(i).map(|r| r.app.exe.clone()))
        };
        let mut rules = Rules::new(kind, text);
        rules.add(&name.unwrap_or_default());
        rules.text().into()
    }

    fn try_save(&self, apps: &str, sites: &str) {
        let rules = both(apps, sites);
        if rules.iter().any(|r| !r.faults().is_empty()) {
            return;
        }
        let old = self.kept();
        let wide = |i: usize| if rules[i] == old[i] { None } else { rules[i].too_wide() };
        let Some((what, line)) = wide(0).map(|l| ("app", l)).or_else(|| wide(1).map(|l| ("website", l))) else {
            return self.save(rules);
        };
        let detail = format!("The rule on line {line} matches everything, so no {what} would be recorded.");
        let q = Question::new(&format!("Exclude every {what}?"), &detail, "Exclude all").with_back("Go back");
        self.questions.ask(q, self.me.call(move |p| p.save(rules.clone())));
    }

    /// The rules that count now.
    fn kept(&self) -> Both {
        let u = &self.saved.settings().borrow().usage;
        [u.hidden_apps.clone(), u.hidden_sites.clone()]
    }

    /// Also for the other rules that are edited in it.
    pub fn close_editor(&self) {
        self.turn.set(self.turn.get().wrapping_add(1));
        self.views.each(|l| l.set_rules_saved(self.turn.get()));
    }

    fn save(&self, rules: Both) {
        let old = self.kept();
        self.close_editor();
        if old == rules {
            return;
        }
        diag::works(Problem::RulesFaulty);
        self.before.replace(Some(old));
        self.tracking.change(|u| [u.hidden_apps, u.hidden_sites] = rules);
        self.rings.ask_again();
        // This also writes what is still in memory, so the answer is up to date.
        self.tracking.ask(Ask::Apps);
        self.tracking.ask(Ask::Sites);
    }

    /// The lists are up to date after saving. Asks about earlier data that has just become hidden.
    fn look_for_hidden(&self) {
        let Some(old) = self.before.take() else { return };
        let now = self.kept();
        let place = |kind| usize::from(kind == Kind::Sites);
        let [apps, sites] = self.recorded(|k, name| now[place(k)].matches(name) && !old[place(k)].matches(name));
        if self.views.settings_in_view().is_none() || apps.is_empty() && sites.is_empty() {
            return;
        }
        let what = amount(apps.len(), sites.len());
        let detail = format!("You recorded {what} before that your rules now exclude. This data is hidden from now on.");
        let q = Question::new("Delete the earlier data too?", &detail, "Delete").or("Keep hidden");
        self.questions.ask(q, self.me.call(move |p| {
            for (kind, names) in [(Kind::Apps, &apps), (Kind::Sites, &sites)] {
                if !names.is_empty() {
                    p.tracking.ask(Ask::ForgetNames(kind, names.clone()));
                }
            }
            p.tracking.ask(Ask::Sites);
        }));
    }
}

impl Page for RulesPage {
    fn connect(&self, l: &Live<'_>) {
        l.set_rules_saved(self.turn.get());
        l.set_apps(self.apps.clone().into());
        l.set_sites(self.sites.clone().into());
        let f = self.me.link(|p, (kind, apps, sites): (i32, SharedString, SharedString)| p.check(kind, &apps, &sites));
        l.on_check_rules(move |kind, apps, sites| f((kind, apps, sites)));
        let f = self.me.link(|p, (apps, sites): (SharedString, SharedString)| p.try_save(&apps, &sites));
        l.on_save_rules(move |apps, sites| f((apps, sites)));
        let me = self.me.weak();
        l.on_add_rule(move |kind, i, text| me.upgrade().map_or(text.clone(), |p| p.add(kind, i, &text)));
        l.on_list_apps(self.me.call(|p| p.tracking.ask(Ask::Apps)));
        l.on_list_sites(self.me.call(|p| p.tracking.ask(Ask::Sites)));
    }

    fn fill(&self, views: &Views) {
        self.fill_lists();
        let [apps, sites] = self.kept();
        views.each(|l| {
            l.set_app_rules(apps.text().into());
            l.set_site_rules(sites.text().into());
            l.set_excepted_text(rules_text(&apps).into());
            l.set_excepted_sites_text(rules_text(&sites).into());
        });
    }

    fn news(&self, r: &Report) {
        if matches!(r, Report::Sites(_)) {
            self.look_for_hidden();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_keep_their_places_in_every_layer() {
        let r = Rules::new(Kind::Apps, "! a\nb.exe\n\n*c*\n/d/\n");
        let all = [&[Look::Note][..], &[Look::Name], &[Look::Wildcard], &[Look::Regex]].map(|looks| layer(&r, looks).to_string());
        assert_eq!(all, ["! a\n\n\n\n", "\nb.exe\n\n\n", "\n\n\n*c*\n", "\n\n\n\n/d/"]);
    }

    #[test]
    fn a_fault_on_the_other_side_is_named() {
        let rules = both("ok.exe\n/(a/", "shop.example");
        assert_eq!(fault(&rules, 0), "Line 2: a closing bracket \")\" is missing. Fix it to save.");
        assert!(fault(&rules, 1).starts_with("Apps, line 2: "));
        assert_eq!(fault(&both("", ""), 0), "");
        assert_eq!(both("", "münchen.de")[1].text(), "xn--mnchen-3ya.de");
    }

    #[test]
    fn amounts() {
        assert_eq!([amount(1, 0), amount(0, 3), amount(2, 1)], ["1 app", "3 websites", "2 apps and 1 website"]);
    }
}
