//! Finds the name of the open file in a window title. Only for apps whose real titles were checked.
//! Everything else in a title, such as folders and typed text, must never get through.

const LONGEST: usize = 255;

struct Rule {
    exe: &'static str,
    /// What the app puts after the file.
    ends: &'static str,
    find: fn(&str) -> Option<&str>,
}

const RULES: [Rule; 8] = [
    Rule { exe: "sumatrapdf.exe", ends: " - SumatraPDF", find: sumatra },
    Rule { exe: "code.exe", ends: " - Visual Studio Code", find: code },
    Rule { exe: "notepad.exe", ends: " - Notepad", find: notepad },
    Rule { exe: "notepad++.exe", ends: " - Notepad++", find: notepad_plus },
    Rule { exe: "winword.exe", ends: " - Word", find: office },
    Rule { exe: "excel.exe", ends: " - Excel", find: office },
    Rule { exe: "powerpnt.exe", ends: " - PowerPoint", find: office },
    Rule { exe: "vlc.exe", ends: " - VLC media player", find: with_ending },
];

fn rule(exe: &str) -> Option<&'static Rule> {
    RULES.iter().find(|r| r.exe.eq_ignore_ascii_case(exe))
}

pub fn reads_titles_of(exe: &str) -> bool {
    rule(exe).is_some()
}

pub fn file_in_title(exe: &str, title: &str) -> Option<String> {
    let r = rule(exe)?;
    let title = title.trim().trim_end_matches(" [Administrator]");
    let name = without_folder((r.find)(title.strip_suffix(r.ends)?)?);
    let name: String = name.chars().filter(|c| !c.is_control()).take(LONGEST).collect();
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

fn without_folder(s: &str) -> &str {
    s.rsplit(['\\', '/']).next().unwrap_or_default()
}

/// `report.pdf` and `.gitignore`, but not `Welcome`, `Untitled-1` or `version 1.2`.
fn with_ending(s: &str) -> Option<&str> {
    let (_, end) = without_folder(s).rsplit_once('.')?;
    let good = (1..=12).contains(&end.len())
        && end.bytes().all(|b| b.is_ascii_alphanumeric())
        && end.bytes().any(|b| b.is_ascii_alphabetic());
    good.then_some(s)
}

/// `file.pdf - [Title inside the document]`
fn sumatra(s: &str) -> Option<&str> {
    with_ending(s.split_once(" - [").map_or(s, |(file, _)| file))
}

/// `● file.rs (Working Tree) - folder`. Only the first part, because the others are folders.
/// An unsaved tab shows the first typed line: `● typed words • Untitled-1 - folder`.
fn code(s: &str) -> Option<&str> {
    if s.contains('•') {
        return None;
    }
    let first = s.split(" - ").next()?.trim_start_matches(['●', ' ']);
    with_ending(first.split_once(" (").map_or(first, |(file, _)| file))
}

/// An unsaved tab shows the first typed words. The mark for unsaved text is the only hint.
fn notepad(s: &str) -> Option<&str> {
    with_ending(s).filter(|s| !s.starts_with(['*', '●']))
}

/// Shows the whole path of a saved file, and only a name such as `new 1` before that.
fn notepad_plus(s: &str) -> Option<&str> {
    let s = s.trim_start_matches('*');
    if s.contains('\\') { Some(s) } else { with_ending(s) }
}

/// `file.docx  -  Read-Only`, `file.docx [Compatibility Mode]`. The ending can be hidden.
fn office(s: &str) -> Option<&str> {
    let s = s.split_once("  -  ").map_or(s, |(file, _)| file);
    let s = s.split_once(" [").map_or(s, |(file, _)| file);
    let mut parts = s.split(" - ");
    let first = parts.next()?;
    // `file.docx - Protected View`
    Some(if with_ending(first).is_some() { first } else { s })
}

/// The page box of SumatraPDF and the text after it, such as `3` and ` / 4`.
pub fn page_of(edit: &str, total: &str) -> Option<u32> {
    let page: u32 = edit.trim().parse().ok()?;
    let count: u32 = total.trim().trim_start_matches('/').trim().parse().ok()?;
    (1..=count).contains(&page).then_some(page)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(exe: &str, title: &str) -> Option<String> {
        file_in_title(exe, title)
    }

    /// Titles read from the real apps on 2026-12-23, and their unsaved forms.
    #[test]
    fn one_rule_for_each_app_seen() {
        for (exe, title, want) in [
            ("SumatraPDF.exe", "countlet-test.pdf - [Any title - here] - SumatraPDF", "countlet-test.pdf"),
            ("SumatraPDF.exe", "a - b.pdf - SumatraPDF", "a - b.pdf"),
            ("Code.exe", "22-panel.png - countlet - Visual Studio Code", "22-panel.png"),
            ("Code.exe", "● app.rs - countlet - Visual Studio Code", "app.rs"),
            ("Code.exe", "app.rs (Working Tree) (app.rs) - countlet - Visual Studio Code", "app.rs"),
            ("Code.exe", ".gitignore - Visual Studio Code", ".gitignore"),
            ("Notepad.exe", "countlet-test.txt - Notepad", "countlet-test.txt"),
            ("notepad++.exe", r"C:\Users\someone\countlet-test.txt - Notepad++", "countlet-test.txt"),
            ("notepad++.exe", r"*D:\x\Makefile - Notepad++ [Administrator]", "Makefile"),
            ("WINWORD.EXE", "countlet-test.docx - Word", "countlet-test.docx"),
            ("WINWORD.EXE", "countlet-test.docx  -  Compatibility Mode - Word", "countlet-test.docx"),
            ("WINWORD.EXE", "countlet-test.docx - Protected View - Word", "countlet-test.docx"),
            ("WINWORD.EXE", "countlet-test - Word", "countlet-test"),
            ("EXCEL.EXE", "countlet-test.csv - Excel", "countlet-test.csv"),
            ("POWERPNT.EXE", "countlet-test.pptx - PowerPoint", "countlet-test.pptx"),
            ("vlc.exe", "countlet-test.wav - VLC media player", "countlet-test.wav"),
        ] {
            assert_eq!(of(exe, title).as_deref(), Some(want), "{title}");
            assert!(reads_titles_of(exe));
        }
    }

    #[test]
    fn no_file_open_gives_nothing() {
        for (exe, title) in [
            ("SumatraPDF.exe", "SumatraPDF"),
            ("Code.exe", "Welcome - my.project - Visual Studio Code"),
            ("Code.exe", "Visual Studio Code"),
            ("Notepad.exe", "Untitled - Notepad"),
            ("notepad++.exe", "*new 1 - Notepad++"),
            ("WINWORD.EXE", "Word"),
            ("vlc.exe", "VLC media player"),
        ] {
            assert_eq!(of(exe, title), None, "{title}");
        }
    }

    #[test]
    fn typed_text_is_never_returned() {
        assert_eq!(of("notepad.exe", "*my password is in x.txt - Notepad"), None);
        assert_eq!(of("notepad.exe", "Dear Anna, thank you - Notepad"), None);
        for typed in ["Login for example.com - user anna", "see foo.bar (x)", "example.com"] {
            let title = format!("● {typed} • Untitled-1 - countlet - Visual Studio Code");
            assert_eq!(of("code.exe", &title), None, "{title}");
        }
    }

    #[test]
    fn a_folder_is_never_returned() {
        for (exe, end) in [("notepad.exe", "Notepad"), ("sumatrapdf.exe", "SumatraPDF"), ("winword.exe", "Word")] {
            assert_eq!(of(exe, &format!(r"C:\Users\someone\x.txt - {end}")).as_deref(), Some("x.txt"));
            assert_eq!(of(exe, &format!(r"C:/Users/someone/ - {end}")), None);
        }
    }

    #[test]
    fn unknown_apps_give_nothing() {
        for exe in ["chrome.exe", "slack.exe", "", "code"] {
            assert!(!reads_titles_of(exe));
            assert_eq!(of(exe, "a.txt - Notepad"), None);
        }
    }

    #[test]
    fn strange_titles_are_safe() {
        let long = "é".repeat(10_000) + ".txt";
        for r in &RULES {
            for s in ["", " - ", " - [", "[", ".", "..", "● ", "*", "😀.txt", "שלום.pdf", "a\u{0}b\n.txt", &long] {
                for title in [s.to_owned(), format!("{s}{}", r.ends)] {
                    if let Some(name) = of(r.exe, &title) {
                        assert!(name.chars().count() <= LONGEST && !name.contains(['\\', '/', '\n']), "{name}");
                    }
                }
            }
        }
        assert_eq!(of("vlc.exe", "😀.mp4 - VLC media player").as_deref(), Some("😀.mp4"));
    }

    #[test]
    fn pages() {
        assert_eq!(page_of("3", " / 4"), Some(3));
        for (edit, total) in [("iv", " / 9"), ("0", " / 4"), ("9", " / 4"), ("", ""), ("3", ""), ("-1", " / 4")] {
            assert_eq!(page_of(edit, total), None);
        }
    }
}
