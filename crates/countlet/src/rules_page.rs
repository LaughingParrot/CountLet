//! The editor for what is never recorded.

use crate::{app::App, diag, dialogs::put, usage::Ask, usage_page::Question, win::link, AppEntry, Live};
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

#[derive(Default)]
pub struct RulesPage {
    /// As they are being edited.
    draft: RefCell<Option<Both>>,
    /// What was saved before the last change, until it is known whether earlier data matches.
    before: RefCell<Option<Both>>,
    saved: Cell<i32>,
    faulty: Rc<VecModel<i32>>,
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

impl App {
    /// The names that were recorded and match, apps in lower case.
    fn recorded(&self, matches: impl Fn(Kind, &str) -> bool) -> [BTreeSet<String>; 2] {
        let page = &self.dialogs.usage;
        let known = page.known.borrow();
        let apps = known.iter().filter(|r| r.recorded && matches(Kind::Apps, &r.app.exe));
        let sites = page.known_sites.borrow();
        [apps.map(|r| r.app.exe.to_lowercase()).collect(), sites.iter().filter(|s| matches(Kind::Sites, s)).cloned().collect()]
    }

    fn check_rules(&self, kind: i32, apps: &str, sites: &str) {
        let shown = usize::from(kind == 1);
        let rules = both(apps, sites);
        let page = &self.dialogs.rules;
        let found = self.recorded(|k, name| rules[usize::from(k == Kind::Sites)].matches(name));
        let n = found[shown].len();
        let matches = match (n, shown) {
            (0, _) => "These rules don't match anything you have recorded.".into(),
            (n, 0) => format!("These rules match {} you have already recorded.", amount(n, 0)),
            (n, _) => format!("These rules match {} you have already recorded.", amount(0, n)),
        };
        self.each_live(|l| draw(l, &rules, shown, &matches, &page.faulty));
        page.draft.replace(Some(rules));
        self.fill_lists();
    }

    /// The apps and websites from which rules can be added.
    pub fn fill_lists(&self) {
        let draft = self.dialogs.rules.draft.borrow();
        let Some([apps, sites]) = draft.as_ref() else { return };
        let page = &self.dialogs.usage;
        let fill = |rows: &VecModel<AppEntry>, all: Vec<AppEntry>| {
            while rows.row_count() > all.len() {
                rows.remove(all.len());
            }
            all.into_iter().enumerate().for_each(|(i, e)| put(rows, i, e));
        };
        let known = page.known.borrow();
        let entry = |name: &str, file: &str, excepted| AppEntry { name: name.into(), file: file.into(), excepted };
        fill(&page.rows, known.iter().map(|r| entry(&r.app.name, &r.app.exe, apps.matches(&r.app.exe))).collect());
        let known = page.known_sites.borrow();
        fill(&page.site_rows, known.iter().map(|s| entry(s, "", sites.matches(s))).collect());
    }

    fn add_rule(&self, kind: i32, i: i32, text: &str) -> SharedString {
        let page = &self.dialogs.usage;
        let i = usize::try_from(i).unwrap_or(usize::MAX);
        let (kind, name) = if kind == 1 {
            (Kind::Sites, page.known_sites.borrow().get(i).cloned())
        } else {
            (Kind::Apps, page.known.borrow().get(i).map(|r| r.app.exe.clone()))
        };
        let mut rules = Rules::new(kind, text);
        rules.add(&name.unwrap_or_default());
        rules.text().into()
    }

    fn try_save_rules(&self, apps: &str, sites: &str) {
        let rules = both(apps, sites);
        if rules.iter().any(|r| !r.faults().is_empty()) {
            return;
        }
        let u = self.settings().borrow().usage.clone();
        let wide = |r: &Rules, old: &Rules| if r == old { None } else { r.too_wide() };
        let line = match (wide(&rules[0], &u.hidden_apps), wide(&rules[1], &u.hidden_sites)) {
            (Some(line), _) => Some((Kind::Apps, line)),
            (_, Some(line)) => Some((Kind::Sites, line)),
            _ => None,
        };
        match line {
            Some((kind, line)) => self.ask_question(Question::Wide(kind, line, Box::new(rules))),
            None => self.save_rules(rules),
        }
    }

    /// Closes the editor.
    pub fn rules_were_saved(&self) {
        let page = &self.dialogs.rules;
        page.saved.set(page.saved.get().wrapping_add(1));
        self.each_live(|l| l.set_rules_saved(page.saved.get()));
    }

    pub fn save_rules(&self, [apps, sites]: Both) {
        let page = &self.dialogs.rules;
        let old = {
            let u = &self.settings().borrow().usage;
            [u.hidden_apps.clone(), u.hidden_sites.clone()]
        };
        self.rules_were_saved();
        if old == [apps.clone(), sites.clone()] {
            return;
        }
        diag::works(Problem::RulesFaulty);
        page.before.replace(Some(old));
        self.change_usage(|u| (u.hidden_apps, u.hidden_sites) = (apps, sites));
        self.ask_all_figures();
        // This also writes what is still in memory, so the answer is up to date.
        self.ask_usage(Ask::Apps);
        self.ask_usage(Ask::Sites);
    }

    /// The lists are up to date after saving. Asks about earlier data that has just become hidden.
    pub fn look_for_hidden(&self) {
        let Some([old_apps, old_sites]) = self.dialogs.rules.before.take() else { return };
        let u = self.settings().borrow().usage.clone();
        let [apps, sites] = self.recorded(|kind, name| match kind {
            Kind::Apps => u.hidden_apps.matches(name) && !old_apps.matches(name),
            Kind::Sites => u.hidden_sites.matches(name) && !old_sites.matches(name),
        });
        if self.settings_in_view().is_some() && !(apps.is_empty() && sites.is_empty()) {
            let what = amount(apps.len(), sites.len());
            self.ask_question(Question::Hidden { what, apps, sites });
        }
    }

    pub fn fill_rules(&self) {
        let s = self.settings().borrow();
        self.each_live(|l| {
            l.set_app_rules(s.usage.hidden_apps.text().into());
            l.set_site_rules(s.usage.hidden_sites.text().into());
        });
    }

    pub fn connect_rules(&self, l: &Live<'_>) {
        l.set_rules_saved(self.dialogs.rules.saved.get());
        let f = self.link(|a, (kind, apps, sites): (i32, SharedString, SharedString)| a.check_rules(kind, &apps, &sites));
        l.on_check_rules(move |kind, apps, sites| f((kind, apps, sites)));
        let f = self.link(|a, (apps, sites): (SharedString, SharedString)| a.try_save_rules(&apps, &sites));
        l.on_save_rules(move |apps, sites| f((apps, sites)));
        let me = self.weak();
        l.on_add_rule(move |kind, i, text| me.upgrade().map_or(text.clone(), |a| a.add_rule(kind, i, &text)));
        let f = self.link(|a, ()| a.ask_usage(Ask::Apps));
        l.on_list_apps(move || f(()));
        let f = self.link(|a, ()| a.ask_usage(Ask::Sites));
        l.on_list_sites(move || f(()));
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
