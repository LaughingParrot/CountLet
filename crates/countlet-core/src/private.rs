//! Takes private details out of a text before the user shares it. It rather removes too much than too little.

use regex_lite::{Captures, Regex, RegexBuilder};

/// Names of this computer that must not appear.
#[derive(Debug, Clone, Default)]
pub struct Known {
    /// The user name, and the name of the user's folder.
    pub users: Vec<String>,
    pub computer: String,
}

/// What was taken out, and how often.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Removed {
    pub names: u32,
    pub folders: u32,
    pub emails: u32,
    pub sites: u32,
    pub apps: u32,
    pub addresses: u32,
    /// Of a Windows account.
    pub accounts: u32,
    /// Passwords, access keys and other long random texts.
    pub keys: u32,
    /// Of phones, cards and the like.
    pub numbers: u32,
}

/// Endings of files that CountLet itself is made of. Such names say nothing about the user.
const OWN_ENDS: [&str; 9] = ["rs", "slint", "db", "json", "wav", "log", "dll", "txt", "js"];
const OWN_FILES: [&str; 8] = [
    "countlet.exe", "usage.db", "settings.json", "countlet.log", "crash.txt", "own-sound.wav", "manifest.json", "countlet-setup.exe",
];

impl Removed {
    fn all(&self) -> [(u32, &'static str); 9] {
        [
            (self.names, "name"),
            (self.folders, "folder path"),
            (self.emails, "email address"),
            (self.sites, "website"),
            (self.apps, "app name"),
            (self.addresses, "network address"),
            (self.accounts, "account ID"),
            (self.keys, "password or key"),
            (self.numbers, "phone or card number"),
        ]
    }

    pub fn is_empty(&self) -> bool {
        *self == Removed::default()
    }

    /// Such as "1 name and 2 folder paths".
    pub fn text(&self) -> String {
        let plural = |n: u32, name: &str| match (n, name.strip_suffix("ss")) {
            (1, _) => format!("1 {name}"),
            (_, Some(_)) => format!("{n} {name}es"),
            _ if name.starts_with("password") => format!("{n} passwords or keys"),
            _ if name.starts_with("phone") => format!("{n} phone or card numbers"),
            _ => format!("{n} {name}s"),
        };
        let parts: Vec<_> = self.all().into_iter().filter(|(n, _)| *n > 0).map(|(n, name)| plural(n, name)).collect();
        match &parts[..] {
            [] => String::new(),
            [one] => one.clone(),
            [most @ .., last] => format!("{} and {last}", most.join(", ")),
        }
    }
}

impl std::ops::Add for Removed {
    type Output = Removed;
    fn add(self, o: Removed) -> Removed {
        Removed {
            names: self.names + o.names,
            folders: self.folders + o.folders,
            emails: self.emails + o.emails,
            sites: self.sites + o.sites,
            apps: self.apps + o.apps,
            addresses: self.addresses + o.addresses,
            accounts: self.accounts + o.accounts,
            keys: self.keys + o.keys,
            numbers: self.numbers + o.numbers,
        }
    }
}

/// Replaces what the expression finds, unless `with` gives nothing, and counts.
fn replace(text: &str, pattern: &str, count: &mut u32, with: impl Fn(&Captures) -> Option<String>) -> String {
    let Ok(r) = RegexBuilder::new(pattern).case_insensitive(true).build() else { return text.into() };
    let new = r.replace_all(text, |c: &Captures| match with(c) {
        Some(new) => {
            *count += 1;
            new
        }
        None => c[0].to_owned(),
    });
    new.into_owned()
}

/// A name can also be part of a longer word, unless it is very short.
fn name_pattern(name: &str) -> Option<Regex> {
    let name = name.trim();
    // Capitals of other letters are ignored too.
    let any_case = |c: char| match c.is_ascii() {
        true => regex_lite::escape(&c.to_string()),
        false => format!("(?:{c}|{}|{})", c.to_lowercase(), c.to_uppercase()),
    };
    let inner: String = name.chars().map(any_case).collect();
    let inner = if name.chars().count() < 4 { format!(r"\b{inner}\b") } else { inner };
    if name.is_empty() {
        return None;
    }
    RegexBuilder::new(&inner).case_insensitive(true).build().ok()
}

pub fn clean(text: &str, known: &Known) -> (String, Removed) {
    let mut n = Removed::default();
    let gone = |what: &str| Some(format!("[{what} removed]"));

    // With "file://" and other schemes first, because the rest would look like a folder.
    let text = replace(text, r#"\b[a-z][a-z0-9+.-]*://[^\s"'<>]+"#, &mut n.sites, |_| gone("website"));
    // In quotes, the end is certain.
    let quoted = r#""(?:[a-z]:[\\/]|\\\\)[^"\r\n]*"|'(?:[a-z]:[\\/]|\\\\)[^'\r\n]*'"#;
    let text = replace(&text, quoted, &mut n.folders, |c| Some(format!("{0}[folder removed]{0}", &c[0][..1])));
    // To the end of the sentence, because folder names can contain spaces.
    let end = r#"[^\r\n"'<>|*?;,()]*"#;
    let folder = format!(r#"(?:\b[a-z]:[\\/]|\\\\|%[a-z_()0-9]+%[\\/]|\bfile:){end}"#);
    let text = replace(&text, &folder, &mut n.folders, |c| {
        let whole = c[0].trim_end();
        // A sentence can go on after ": ".
        let (path, rest) = whole.find(": ").map_or((whole, ""), |at| whole.split_at(at));
        let last = path.rsplit(['\\', '/']).next().unwrap_or("");
        let word = last.split_whitespace().next().unwrap_or("");
        let own = OWN_FILES.iter().any(|f| word.eq_ignore_ascii_case(f));
        let file = if own { format!("\\{last}") } else { String::new() };
        let space = &c[0][whole.len()..];
        Some(format!("[folder removed]{file}{rest}{space}"))
    });
    let text = replace(&text, r"[^\s@<>()\[\]:;,]+@[^\s@<>()\[\]:;,]+\.[^\s@<>()\[\]:;,.]+", &mut n.emails, |_| gone("email"));

    let text = replace(&text, r"\bS-1-\d+(?:-\d+)+\b", &mut n.accounts, |_| gone("account"));
    // What follows the word is secret, however short it is.
    let secret = r#"\b(password|passwort|passcode|pin|token|secret|api[ _-]?key)(\s*[:=]\s*|\s+is\s+)([^\s\[][^\s]*)"#;
    let text = replace(&text, secret, &mut n.keys, |c| Some(format!("{}{}[key removed]", &c[1], &c[2])));
    let text = replace(&text, r"[a-z0-9_-]{24,}", &mut n.keys, |c| {
        let digits = c[0].chars().filter(char::is_ascii_digit).count();
        if digits >= 3 && digits < c[0].len() && c[0].chars().any(|c| c.is_ascii_alphabetic()) { gone("key") } else { None }
    });

    let mut text = text;
    for name in known.users.iter().chain([&known.computer]) {
        let Some(r) = name_pattern(name) else { continue };
        n.names += r.find_iter(&text).count() as u32;
        text = r.replace_all(&text, "[name removed]").into_owned();
    }

    let text = replace(&text, r"\b\d{1,3}(?:\.\d{1,3}){3}\b|\b[0-9a-f]{1,4}(?::[0-9a-f]{0,4}){4,7}\b", &mut n.addresses, |_| gone("address"));
    // Shortened with "::", which program code uses too, or with "-" as Windows shows network cards.
    let short = r"\b(?:[0-9a-f]{1,4}:){1,6}(?::[0-9a-f]{1,4}){1,6}\b|\b[0-9a-f]{2}(?:-[0-9a-f]{2}){5}\b";
    let has_digit = |s: &str| s.contains(|c: char| c.is_ascii_digit());
    let text = replace(&text, short, &mut n.addresses, |c| if has_digit(&c[0]) { gone("address") } else { None });
    let text = replace(&text, r"\+?\(?\d(?:[ .()/-]{0,2}\d){8,18}\b", &mut n.numbers, |c| {
        let is_date = c[0].as_bytes().windows(10).any(|w| {
            w.iter().enumerate().all(|(i, b)| if i == 4 || i == 7 { *b == b'-' } else { b.is_ascii_digit() })
        });
        let digits = c[0].chars().filter(char::is_ascii_digit).count();
        // A plain shorter number can be an error of Windows.
        let grouped = c[0].starts_with('+') || c[0].len() - digits >= 2 || digits >= 13;
        if grouped && !is_date { gone("number") } else { None }
    });
    let text = replace(&text, r"[\w+-]+(?:\.[\w+-]+)*\.exe\b", &mut n.apps, |c| {
        if OWN_FILES.iter().any(|f| c[0].eq_ignore_ascii_case(f)) { None } else { gone("app") }
    });
    let site = r"[^\W_][\w-]*(?:\.[\w-]+)*\.([a-z][a-z0-9-]+)\b";
    let text = replace(&text, site, &mut n.sites, |c| {
        let is_own = OWN_ENDS.iter().any(|e| c[1].eq_ignore_ascii_case(e));
        if is_own || OWN_FILES.iter().any(|f| c[0].eq_ignore_ascii_case(f)) { None } else { gone("website") }
    });
    (text, n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known() -> Known {
        Known { users: vec!["Maria".into(), "maria.lópez".into(), "Al".into()], computer: "DESK-77".into() }
    }

    fn cleaned(text: &str) -> String {
        clean(text, &known()).0
    }

    #[test]
    fn private_details_go() {
        for (text, want) in [
            (r"no file C:\Users\maria\My Docs\plan b.txt", "no file [folder removed]"),
            (r#"open "C:\Users\maria\Q3 (new), final.txt" now"#, r#"open "[folder removed]" now"#),
            (r"open 'c:\\Users\\maria\\Q3, final.txt' now", "open '[folder removed]' now"),
            (r"C:\Users\maria\AppData\Local\CountLet\usage.db: denied", r"[folder removed]\usage.db: denied"),
            (r"at D:/work/secret, then", "at [folder removed], then"),
            (r"\\server\share\x and more", "[folder removed]"),
            (r"%APPDATA%\CountLet", "[folder removed]"),
            ("Hi, I am MARIA on desk-77", "Hi, I am [name removed] on [name removed]"),
            ("maria2000 and Al, but also Always", "[name removed]2000 and [name removed], but also Always"),
            ("write to maria.x@mail.example.", "write to [email removed]."),
            ("mail me: a+b@c-d.co.uk, thanks", "mail me: [email removed], thanks"),
            ("see https://shop.example/a?b=c now", "see [website removed] now"),
            ("on www.shop.example and m.shop.example!", "on [website removed] and [website removed]!"),
            ("file:///C:/Users/maria/a.pdf", "[website removed]"),
            ("Notes+.exe hides it, countlet.exe does not", "[app removed] hides it, countlet.exe does not"),
            ("from 192.168.1.20 and fe80:0:0:0:1:2:3:4", "from [address removed] and [address removed]"),
            ("on fe80::1ff:fe23:4567 or 2001:db8::1, card 00-1A-2b-3C-4d-5E", "on [address removed] or [address removed], card [address removed]"),
            ("user S-1-5-21-1004336348-1177238915-682003330-512.", "user [account removed]."),
            ("Password: hunter2, API key=abc and my pin is 1234", "Password: [key removed] API key=[key removed] and my pin is [key removed]"),
            ("used ghp_16C7e42F292c6912E7710c838347Ae178B4a today", "used [key removed] today"),
            ("id 3f2504e0-4f89-11d3-9a0c-0305e82c3301", "id [key removed]"),
            ("call +1 (555) 010-9999 or 030 1234 5678", "call [number removed] or [number removed]"),
            ("card 4111 1111 1111 1111, 4111111111111111", "card [number removed], [number removed]"),
        ] {
            assert_eq!(cleaned(text), want, "{text}");
        }
    }

    #[test]
    fn other_names_in_other_letters() {
        let known = Known { users: vec!["Émile".into()], computer: String::new() };
        assert_eq!(clean("émile, ÉMILE", &known).0, "[name removed], [name removed]");
    }

    #[test]
    fn what_a_report_needs_stays() {
        for fine in [
            r"crates\countlet\src\app.rs:120:9: index out of bounds",
            "fault C0000005 at countlet.exe+1A2B3C",
            "2026-12-23 14:41:07  0.1.0  USAGE-SAVE  failed  10",
            "CountLet 0.1.0, Windows 11, build 26300",
            "2026-12-23 14:41:07  0.1.0  SETTINGS-SAVE  failed  -2147024891",
            "panicked at core::slice::index: index 12 of std::vec::Vec, 0x800706BA",
            "about 1234567890 ms on 2026-12-23 at 14 h",
            "It stopped at 10:15. Then it worked again, e.g. in settings.json",
            "",
        ] {
            assert_eq!(clean(fine, &known()), (fine.to_owned(), Removed::default()));
        }
    }

    #[test]
    fn it_says_what_was_removed() {
        let (text, n) = clean("maria: C:\\a b\\c\nD:\\x\nmaria@a.example a.example b.example", &known());
        assert_eq!(n.text(), "1 name, 2 folder paths, 1 email address and 2 websites");
        assert_eq!(clean(&text, &known()), (text, Removed::default()), "nothing more the second time");
        assert_eq!(Removed { addresses: 2, ..n }.text().split(" and ").last(), Some("2 network addresses"));
        assert_eq!(Removed { names: 1, ..Default::default() }.text(), "1 name");
        assert!(Removed::default().is_empty() && Removed::default().text().is_empty() && !(n + n).is_empty());
    }
}
