//! What the user never wants recorded: one rule per line, much like the lists of an ad blocker.

use crate::browser::{host, is_inside, is_within, typed_site};
use regex_lite::{Regex, RegexBuilder};
use serde::{Deserialize, Deserializer, Serializer};
use std::sync::Arc;

pub const MAX_LINES: usize = 1000;
/// Of one compiled expression, in bytes.
const MAX_SIZE: usize = 200_000;
/// Names that have little in common. A rule that matches all of them matches practically everything.
const SOME_APPS: [&str; 5] = ["a.exe", "zq9.exe", "my notes.exe", "ärger.exe", "x-7_b.exe"];
const SOME_SITES: [&str; 5] = ["a.example", "shop.test", "x7-q.org", "vw3.de", "10.0.0.1"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Apps,
    Sites,
}

/// How the editor shows a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Empty,
    Note,
    Name,
    Wildcard,
    Regex,
}

#[derive(Debug, Clone)]
enum Test {
    /// An app with or without its ending, or a site with all below it.
    Name(String),
    Wildcard(String),
    Regex(Regex),
}

#[derive(Debug, Clone)]
pub struct Line {
    pub look: Look,
    /// Why the line cannot be used. Nothing for a note or an empty line.
    test: Option<Result<Test, &'static str>>,
}

/// A list as the user wrote it, ready for use.
#[derive(Debug, Clone)]
pub struct Rules {
    kind: Kind,
    text: String,
    lines: Arc<[Line]>,
    /// There are more lines than allowed.
    cut: bool,
}

impl PartialEq for Rules {
    fn eq(&self, other: &Rules) -> bool {
        (self.kind, &self.text) == (other.kind, &other.text)
    }
}
impl Eq for Rules {}

impl Rules {
    pub fn new(kind: Kind, text: &str) -> Rules {
        let text = text.replace('\r', "");
        let lines = text.lines().take(MAX_LINES).map(|l| Line::new(kind, l.trim())).collect();
        let cut = text.lines().nth(MAX_LINES).is_some();
        Rules { kind, text, lines, cut }
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn lines(&self) -> &[Line] {
        &self.lines
    }

    fn tests(&self) -> impl Iterator<Item = (usize, &Test)> {
        self.lines.iter().enumerate().filter_map(|(i, l)| Some((i + 1, l.test.as_ref()?.as_ref().ok()?)))
    }

    /// The rules in use, each with its place among all lines.
    pub fn entries(&self) -> Vec<(usize, &str)> {
        self.tests().filter_map(|(line, _)| Some((line - 1, self.text.lines().nth(line - 1)?.trim()))).collect()
    }

    /// The list without the line at this place. The notes and all other lines stay as they are.
    pub fn without(&self, line: usize) -> Rules {
        let rest = self.text.split_inclusive('\n').enumerate().filter(|(i, _)| *i != line).map(|(_, l)| l);
        Rules::new(self.kind, &rest.collect::<String>())
    }

    /// Without notes, empty and faulty lines.
    pub fn count(&self) -> usize {
        self.tests().count()
    }

    pub fn matches(&self, name: &str) -> bool {
        let name = name.to_lowercase();
        if self.kind == Kind::Sites && is_inside(&name) {
            // What is written for websites is not meant for the pages of the browser itself.
            return self.tests().any(|(_, t)| matches!(t, Test::Name(rule) if *rule == name));
        }
        // A rule means the whole site, whatever part of it is shown.
        let name = if self.kind == Kind::Sites { host(&name) } else { &name };
        self.tests().any(|(_, t)| t.matches(self.kind, name))
    }

    /// The numbers of the lines that cannot be used, from 1, and why.
    pub fn faults(&self) -> Vec<(usize, String)> {
        let faults = self.lines.iter().enumerate().filter_map(|(i, l)| match &l.test {
            Some(Err(why)) => Some((i + 1, why.to_string())),
            _ => None,
        });
        let cut = self.cut.then(|| (MAX_LINES + 1, format!("only {MAX_LINES} lines are possible")));
        faults.chain(cut).collect()
    }

    /// The first line that matches practically everything.
    pub fn too_wide(&self) -> Option<usize> {
        let some = if self.kind == Kind::Apps { SOME_APPS } else { SOME_SITES };
        self.tests().find(|(_, t)| some.iter().all(|name| t.matches(self.kind, name))).map(|(line, _)| line)
    }

    /// Names of websites as browsers give them. `plain` changes other letters into that form.
    pub fn with_plain_names(&self, plain: impl Fn(&str) -> Option<String>) -> Rules {
        let change = |l: &str| match Line::new(self.kind, l.trim()).test {
            Some(Ok(Test::Name(name))) if self.kind == Kind::Sites && !name.is_ascii() => plain(&name),
            _ => None,
        };
        let lines: Vec<_> = self.text.lines().map(|l| change(l).unwrap_or_else(|| l.to_owned())).collect();
        let end = if self.text.ends_with('\n') { "\n" } else { "" };
        Rules::new(self.kind, &(lines.join("\n") + end))
    }

    /// Puts exactly this name into the list or takes it out. What the user has written for more than this stays.
    /// Whether it is now as wanted.
    pub fn set(&mut self, name: &str, on: bool) -> bool {
        if on {
            self.add(name);
            return self.matches(name);
        }
        let name = name.to_lowercase();
        let odd = format!("/^{}$/", regex_lite::escape(&name));
        let is_own = |r: &Rules, i: usize, t: &Test| match t {
            Test::Name(rule) if r.kind == Kind::Sites => rule.as_str() == host(&name),
            Test::Name(_) => t.matches(r.kind, &name),
            _ => r.text.lines().nth(i).is_some_and(|l| l.trim() == odd),
        };
        let mut new = self.clone();
        loop {
            let Some(line) = new.tests().map(|(line, t)| (line - 1, t)).find(|(i, t)| is_own(&new, *i, t)).map(|(i, _)| i) else { break };
            new = new.without(line);
        }
        let free = !new.matches(&name);
        if free {
            *self = new;
        }
        free
    }

    /// Adds a rule for exactly this name, unless one matches it already.
    pub fn add(&mut self, name: &str) {
        if name.is_empty() || self.matches(name) {
            return;
        }
        let name = name.to_lowercase();
        let is_plain = |rule: &str| {
            let only = Line::new(self.kind, rule);
            rule == rule.trim() && matches!(only.test, Some(Ok(Test::Name(n))) if n == *rule)
        };
        let rule = if is_plain(&name) { name } else { format!("/^{}$/", regex_lite::escape(&name)) };
        let end = if self.text.is_empty() || self.text.ends_with('\n') { "" } else { "\n" };
        *self = Rules::new(self.kind, &format!("{}{end}{rule}\n", self.text));
    }
}

impl Line {
    fn new(kind: Kind, line: &str) -> Line {
        let look = match line.chars().next() {
            None => Look::Empty,
            Some('!') => Look::Note,
            Some('/') => Look::Regex,
            _ if line.contains('*') => Look::Wildcard,
            _ => Look::Name,
        };
        let test = match (look, kind) {
            (Look::Empty | Look::Note, _) => None,
            // Browsers give such names in another form, so the rule would hide nothing.
            (Look::Regex | Look::Wildcard, Kind::Sites) if !line.is_ascii() => {
                Some(Err("only English letters work with * and /, so enter the full website"))
            }
            (Look::Regex, _) => Some(regex(line).map(Test::Regex)),
            (_, Kind::Apps) => Some(app(line, look)),
            (_, Kind::Sites) => Some(site(line, look)),
        };
        Line { look, test }
    }
}

fn app(line: &str, look: Look) -> Result<Test, &'static str> {
    if line.contains(['\\', '/', ':', '"', '<', '>', '|', '?']) {
        return Err("enter only the file name, such as notes.exe");
    }
    let name = line.to_lowercase();
    Ok(if look == Look::Wildcard { Test::Wildcard(name) } else { Test::Name(name) })
}

fn site(line: &str, look: Look) -> Result<Test, &'static str> {
    const WHOLE: &str = "enter a full website, such as shop.example";
    // As ad blockers write it.
    let line = line.strip_prefix("||").unwrap_or(line);
    let line = line.strip_suffix('^').unwrap_or(line);
    if look == Look::Name && is_inside(line) {
        return Ok(Test::Name(line.to_owned()));
    }
    if look == Look::Name {
        return typed_site(line).map(Test::Name).ok_or(WHOLE);
    }
    let rest = line.split_once("://").map_or(line, |(_, rest)| rest).to_lowercase();
    let (host, path) = rest.split_once('/').unwrap_or((&rest, ""));
    if !matches!(path, "" | "*") {
        return Err("use only the website, without the rest of the address");
    }
    let fine = |c: char| c.is_alphanumeric() || ".-_:[]*".contains(c);
    if host.is_empty() || !host.chars().all(fine) {
        return Err(WHOLE);
    }
    Ok(Test::Wildcard(host.strip_prefix("www.").unwrap_or(host).to_owned()))
}

fn regex(line: &str) -> Result<Regex, &'static str> {
    // Capitals never matter, so the usual sign for that changes nothing.
    let line = line.strip_suffix('i').filter(|l| l.len() > 2 && l.ends_with('/')).unwrap_or(line);
    let inner = &line[1..];
    if inner.is_empty() || inner == "/" {
        return Err("the regular expression is empty");
    }
    let Some(inner) = inner.strip_suffix('/') else {
        return Err("add a / at the end of the regular expression");
    };
    // The library ignores only the capitals of English letters.
    let lower = |c: char| if c.is_ascii() { c.to_string() } else { c.to_lowercase().to_string() };
    let inner: String = inner.chars().map(lower).collect();
    let built = RegexBuilder::new(&inner).case_insensitive(true).size_limit(MAX_SIZE).build();
    built.map_err(|e| explain(&e.to_string()))
}

/// The library explains faults only in a sentence for programmers.
fn explain(fault: &str) -> &'static str {
    let has = |part: &str| fault.contains(part);
    if has("without matching '('") {
        "an opening bracket \"(\" is missing"
    } else if has("closing ')'") {
        "a closing bracket \")\" is missing"
    } else if has("closing bracket") || has("unclosed character class") {
        "a closing bracket \"]\" is missing"
    } else if has("unclosed") && has("repetition") || has("closing brace") {
        "a closing bracket \"}\" is missing"
    } else if has("must be applied") {
        "a repeat sign such as * or + needs something before it"
    } else if has("look-around") {
        "look-ahead and look-behind are not supported"
    } else if has("size") || has("nesting") || has("too many") {
        "the regular expression is too long"
    } else {
        "the regular expression is not valid"
    }
}

impl Test {
    /// `name` is in lower case.
    fn matches(&self, kind: Kind, name: &str) -> bool {
        match (self, kind) {
            (Test::Name(rule), Kind::Apps) => name == rule || name.strip_suffix(".exe") == Some(rule),
            (Test::Name(rule), Kind::Sites) => is_within(name, rule),
            (Test::Wildcard(rule), _) => fits(rule, name),
            (Test::Regex(rule), _) => rule.is_match(name),
        }
    }
}

/// Whether the whole name fits a rule in which `*` stands for any text.
fn fits(rule: &str, name: &str) -> bool {
    let Some((start, rest)) = rule.split_once('*') else { return rule == name };
    let Some(mut name) = name.strip_prefix(start) else { return false };
    let (middle, end) = rest.rsplit_once('*').unwrap_or(("", rest));
    for part in middle.split('*') {
        // The first place is always the best one, because it leaves the most for what follows.
        let Some(at) = name.find(part) else { return false };
        name = &name[at + part.len()..];
    }
    name.ends_with(end)
}

pub fn read_apps<'a, D: Deserializer<'a>>(d: D) -> Result<Rules, D::Error> {
    Ok(Rules::new(Kind::Apps, &String::deserialize(d)?))
}

pub fn read_sites<'a, D: Deserializer<'a>>(d: D) -> Result<Rules, D::Error> {
    Ok(Rules::new(Kind::Sites, &String::deserialize(d)?))
}

pub fn write<S: Serializer>(rules: &Rules, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&rules.text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sites(text: &str) -> Rules {
        Rules::new(Kind::Sites, text)
    }

    fn apps(text: &str) -> Rules {
        Rules::new(Kind::Apps, text)
    }

    #[test]
    fn a_website_stands_for_everything_below_it() {
        for rule in ["shop.example", " WWW.Shop.Example ", "https://shop.example/a?b=c", "||shop.example^", "shop.example/"] {
            let r = sites(rule);
            assert_eq!(r.faults(), [], "{rule}");
            assert!(r.matches("shop.example") && r.matches("m.shop.example"), "{rule}");
            assert!(!r.matches("myshop.example") && !r.matches("shop.example.org") && !r.matches("example"), "{rule}");
        }
        assert!(sites("localhost").matches("localhost") && sites("[::1]").matches("[::1]"));
    }

    #[test]
    fn single_rules_are_listed_and_taken_out() {
        let r = apps("! mine\r\n a.exe \n\nbad/name\nb*\n");
        assert_eq!(r.entries(), [(1, "a.exe"), (4, "b*")], "no notes and nothing faulty");
        assert_eq!(r.without(1).text(), "! mine\n\nbad/name\nb*\n");
        assert_eq!((r.without(4).without(1).count(), r.without(99) == r), (0, true));
        assert_eq!(apps("a.exe\nb.exe").without(1).text(), "a.exe\n");
        assert_eq!(apps("a.exe").without(0).text(), "");
    }

    #[test]
    fn an_app_goes_by_its_file_name() {
        for rule in ["notes.exe", "Notes.EXE", " notes "] {
            let r = apps(rule);
            assert!(r.matches("notes.exe") && r.matches("NOTES.exe"), "{rule}");
            assert!(!r.matches("mynotes.exe") && !r.matches("notes2.exe"), "{rule}");
        }
        assert!(!apps("notes.exe").matches("notes"), "another file");
        assert!(apps("ÄRGER.exe").matches("ärger.exe"));
        assert!(!apps("a.exe").matches("aXexe"), "a point is only a point");
    }

    #[test]
    fn pages_of_a_browser_are_meant_only_by_their_own_name() {
        let mut r = sites("page:wallet\n*\n/page/");
        assert!(r.faults().is_empty() && r.matches("page:wallet"));
        assert!(!r.matches("page:rewards") && !r.matches("private:windows") && r.matches("page.example"));
        r.add("page:rewards");
        assert!(r.matches("page:rewards") && r.set("page:rewards", false) && !r.matches("page:rewards"));
        assert_eq!(sites("page:Two words").count(), 0);
    }

    #[test]
    fn a_star_stands_for_any_text() {
        for (rule, yes, no) in [
            ("*game*", "gamebar.exe", "notes.exe"),
            ("game*", "game.exe", "mygame.exe"),
            ("*.scr", "a.scr", "a.scr.exe"),
            ("a*b*c", "a-b-c", "a-c-b"),
            ("a*a", "aa", "a"),
            ("*ab*ab", "abxab", "ab"),
            ("a**b", "ab", "ba"),
        ] {
            let r = apps(rule);
            assert!(r.matches(yes) && !r.matches(no), "{rule}");
        }
        let r = sites("*.pay.example\n||mail.*.example^\nhttps://a*.test/*");
        assert_eq!(r.faults(), []);
        assert!(r.matches("my.pay.example") && !r.matches("pay.example"));
        assert!(r.matches("mail.x.example") && r.matches("abc.test") && !r.matches("b.test"));
    }

    #[test]
    fn a_regular_expression_finds_a_part() {
        let r = sites(r"/^(mail|chat)\.work\.example$/");
        assert!(r.matches("mail.work.example") && !r.matches("mail.work.example.org") && !r.matches("x.mail.work.example"));
        assert!(sites("/Clinic/").matches("my-clinic.example"), "capitals do not matter");
        assert!(apps("/ÄRGER/").matches("ärger.exe") && apps(r"/^a\d+\.exe$/").matches("A12.EXE"));
    }

    #[test]
    fn notes_and_empty_lines_count_for_nothing() {
        let r = sites("! Money: *\n\n   \n!shop.example\r\n a.example\r\n");
        assert_eq!((r.faults(), r.count(), r.too_wide()), (vec![], 1, None));
        assert!(r.matches("a.example") && !r.matches("shop.example"));
        let kinds: Vec<_> = r.lines().iter().map(|l| l.look).collect();
        assert_eq!(kinds, [Look::Note, Look::Empty, Look::Empty, Look::Note, Look::Name]);
        assert_eq!(sites("").count(), 0);
        assert!(!sites("").matches("") && !sites("\n\n").matches("a.example"));
    }

    #[test]
    fn faulty_lines_say_why() {
        for (rule, why) in [
            ("/(private/", "a closing bracket \")\" is missing"),
            ("/private)/", "an opening bracket \"(\" is missing"),
            ("/[a-z/", "a closing bracket \"]\" is missing"),
            ("/a{2/", "a closing bracket \"}\" is missing"),
            ("/+a/", "a repeat sign such as * or + needs something before it"),
            ("/(?=a)/", "look-ahead and look-behind are not supported"),
            ("/a", "add a / at the end of the regular expression"),
            ("//", "the regular expression is empty"),
            ("/", "the regular expression is empty"),
            ("/a{9999}{9999}/", "the regular expression is too long"),
            ("shop", "enter a full website, such as shop.example"),
            ("a b.example", "enter a full website, such as shop.example"),
            ("*ü.example", "only English letters work with * and /, so enter the full website"),
            ("/ü/", "only English letters work with * and /, so enter the full website"),
            ("*/x", "use only the website, without the rest of the address"),
        ] {
            let r = sites(&format!("ok.example\n{rule}\n"));
            assert_eq!(r.faults(), [(2, why.to_owned())], "{rule}");
            assert!(r.matches("ok.example") && !r.matches("other.example"), "{rule}");
            assert_eq!(r.lines()[1].look, if rule.starts_with('/') { Look::Regex } else { r.lines()[1].look });
        }
        for bad in ["C:\\x\\a.exe", "a/b.exe", "a\"b"] {
            assert_eq!(apps(bad).faults(), [(1, "enter only the file name, such as notes.exe".to_owned())], "{bad}");
        }
        let many = "a.example\n".repeat(MAX_LINES + 1);
        assert_eq!(sites(&many).faults(), [(MAX_LINES + 1, "only 1000 lines are possible".to_owned())]);
        assert_eq!(sites(&"a.example\n".repeat(MAX_LINES)).faults(), []);
    }

    #[test]
    fn rules_that_match_everything() {
        for wide in ["*", "**", "/.*/", "/a?/", "*.*", "/./"] {
            assert_eq!(sites(&format!("a.example\n{wide}")).too_wide(), Some(2), "{wide}");
        }
        for fine in ["*.example", "/e/", "*a*", "a.example"] {
            assert_eq!(sites(fine).too_wide(), None, "{fine}");
        }
        assert_eq!(apps("*.exe").too_wide(), Some(1));
        assert_eq!(apps("*game*").too_wide(), None);
    }

    #[test]
    fn adding_a_name() {
        let mut r = apps("! mine\na.exe");
        r.add("B.exe");
        r.add("A.EXE");
        assert_eq!(r.text(), "! mine\na.exe\nb.exe\n");
        for odd in ["!x.exe", "a+b(1).exe", " x.exe"] {
            let mut r = apps("");
            r.add(odd);
            assert_eq!(r.faults(), []);
            assert!(r.matches(odd), "{odd} gave {}", r.text());
        }
        let mut r = apps("");
        r.add("");
        assert_eq!(r.text(), "");
    }

    #[test]
    fn a_rule_for_the_whole_website_stays() {
        let mut r = sites("bank.example\n");
        assert!(!r.set("online.bank.example", false) && r.text() == "bank.example\n");
        assert!(r.set("bank.example", false) && r.text().is_empty());
    }

    #[test]
    fn names_with_other_letters() {
        let plain = |s: &str| Some(s.replace('ü', "ue"));
        assert_eq!(sites("! ü\nMünze.example\na.example\n").with_plain_names(plain).text(), "! ü\nmuenze.example\na.example\n");
        assert_eq!(apps("ü.exe").with_plain_names(plain).text(), "ü.exe");
    }

    #[test]
    fn a_long_name_and_an_evil_rule_take_no_time() {
        let start = std::time::Instant::now();
        let name = "a".repeat(253);
        assert!(!sites("/(a+)+$b/\n/(a|aa)+c/\n*a*a*a*a*a*a*a*a*a*a*b").matches(&name));
        assert!(start.elapsed().as_millis() < 500, "{:?}", start.elapsed());
    }
}
