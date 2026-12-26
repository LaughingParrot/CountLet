//! Making CountLet known to browsers, and the folder with the extension that they load.

use countlet_core::{browser::{manifest, HOST}, replace_file};
use std::{fs, io, path::{Path, PathBuf}};
use windows::{core::HSTRING, Win32::{Foundation::ERROR_FILE_NOT_FOUND, System::Registry::*}};

/// Where each browser keeps its own settings, and whether it is of the Firefox kind.
const BROWSERS: [(&str, bool); 6] = [
    ("Google\\Chrome", false),
    ("Microsoft\\Edge", false),
    ("BraveSoftware\\Brave-Browser", false),
    ("Vivaldi", false),
    ("Chromium", false),
    ("Mozilla", true),
];

fn has_key(path: &str) -> bool {
    let mut key = HKEY::default();
    let found = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(path), None, KEY_READ, &mut key) };
    if found.is_ok() {
        let _ = unsafe { RegCloseKey(key) };
    }
    found.is_ok()
}

/// The text of a key itself.
fn value_of(key: &HSTRING) -> Option<String> {
    let mut text = [0u16; 1024];
    let mut size = size_of_val(&text) as u32;
    let out = Some(text.as_mut_ptr().cast());
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key, None, RRF_RT_REG_SZ, None, out, Some(&mut size)) }.ok().ok()?;
    let end = text.iter().position(|c| *c == 0)?;
    String::from_utf16(&text[..end]).ok()
}

/// Lets the extension in all browsers of this user reach CountLet, or takes that back.
pub fn register(folder: &Path, on: bool) -> io::Result<()> {
    register_in("Software", folder, on)
}

fn register_in(root: &str, folder: &Path, on: bool) -> io::Result<()> {
    let files = [folder.join("chromium.json"), folder.join("firefox.json")];
    if on {
        let exe = std::env::current_exe()?;
        fs::create_dir_all(folder)?;
        for (file, firefox) in files.iter().zip([false, true]) {
            let text = manifest(&exe.to_string_lossy(), firefox);
            if fs::read_to_string(file).ok().as_ref() != Some(&text) {
                replace_file(file, text.as_bytes())?;
            }
        }
    }
    for (browser, firefox) in BROWSERS {
        let key = HSTRING::from(format!("{root}\\{browser}\\NativeMessagingHosts\\{HOST}"));
        let file = HSTRING::from(files[usize::from(firefox)].as_path());
        if !on {
            // Another copy of CountLet may have its own.
            if value_of(&key).is_some_and(|old| !old.eq_ignore_ascii_case(&file.to_string_lossy())) {
                continue;
            }
            match unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &key) } {
                ERROR_FILE_NOT_FOUND => {}
                code => code.ok().map_err(io::Error::from)?,
            }
        } else if has_key(&format!("{root}\\{browser}")) {
            let size = (file.len() as u32 + 1) * 2;
            let value = Some(file.as_ptr().cast());
            unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &key, None, REG_SZ.0, value, size) }
                .ok()
                .map_err(io::Error::from)?;
        }
    }
    if !on {
        for f in files {
            let _ = fs::remove_file(f);
        }
    }
    Ok(())
}

/// A file of the extension, as it is in this program.
macro_rules! file {
    ($name:literal) => {
        ($name, include_bytes!(concat!("../../../../../extension/", $name)).as_slice())
    };
}

const FILES: [(&str, &[u8]); 21] = [
    file!("background.js"),
    file!("pages.js"),
    file!("icon.js"),
    file!("kit.js"),
    file!("symbols.js"),
    file!("look.css"),
    file!("options.html"),
    file!("options.css"),
    file!("options.js"),
    file!("popup.html"),
    file!("popup.css"),
    file!("popup.js"),
    file!("here.js"),
    file!("day.js"),
    file!("chat.js"),
    file!("insert.js"),
    file!("icon-16.png"),
    file!("icon-48.png"),
    file!("icon-128.png"),
    file!("icon-chat-16.png"),
    file!("icon-chat-48.png"),
];

fn extension_in(folder: &Path, firefox: bool) -> PathBuf {
    folder.join(if firefox { "Firefox extension" } else { "Extension" })
}

/// Brings the copies of the extension up to date that browsers were given. They read them again when they start.
pub fn refresh_extension(folder: &Path) -> io::Result<()> {
    for firefox in [false, true] {
        if extension_in(folder, firefox).is_dir() {
            write_extension(folder, firefox)?;
        }
    }
    Ok(())
}

/// Writes the extension as a folder that a browser can load. Gives that folder.
pub fn write_extension(folder: &Path, firefox: bool) -> io::Result<PathBuf> {
    let to = extension_in(folder, firefox);
    fs::create_dir_all(&to)?;
    let (_, manifest) = if firefox { file!("manifest.firefox.json") } else { file!("manifest.json") };
    for (name, bytes) in FILES.into_iter().chain([("manifest.json", manifest)]) {
        let file = to.join(name);
        if fs::read(&file).ok().as_deref() != Some(bytes) {
            replace_file(&file, bytes)?;
        }
    }
    Ok(to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use countlet_core::browser::{CHROMIUM_ID, FIREFOX_ID};
    use windows::core::w;

    #[test]
    fn browsers_find_countlet_only_while_it_is_wanted() {
        let root = format!("Software\\CountLet-link-test-{}", std::process::id());
        let dir = std::env::temp_dir().join(format!("countlet-link-{}", std::process::id()));
        let make = HSTRING::from(format!("{root}\\Google\\Chrome"));
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &make, w!("x"), REG_SZ.0, Some([0u16; 1].as_ptr().cast()), 2) }.ok().unwrap();
        let key = format!("{root}\\Google\\Chrome\\NativeMessagingHosts\\{HOST}");
        register_in(&root, &dir, true).unwrap();
        register_in(&root, &dir, true).unwrap();
        let on = (has_key(&key), has_key(&format!("{root}\\Vivaldi")), dir.join("chromium.json").exists());
        register_in(&root, &dir.join("another"), false).unwrap();
        let kept = has_key(&key);
        register_in(&root, &dir, false).unwrap();
        register_in(&root, &dir, false).unwrap();
        let off = (has_key(&key), has_key(&format!("{root}\\Google\\Chrome")), dir.join("chromium.json").exists());
        let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(root)) };
        let _ = fs::remove_dir_all(dir);
        assert_eq!(on, (true, false, true), "only browsers that are there");
        assert!(kept, "another copy's entry");
        assert_eq!(off, (false, true, false));
    }

    #[test]
    fn the_extension_is_complete() {
        let dir = std::env::temp_dir().join(format!("countlet-extension-{}", std::process::id()));
        refresh_extension(&dir).unwrap();
        assert!(!dir.exists(), "nobody has asked for one yet");
        for firefox in [false, true] {
            let to = write_extension(&dir, firefox).unwrap();
            fs::write(to.join("popup.js"), "of an older version").unwrap();
            refresh_extension(&dir).unwrap();
            assert!(!fs::read_to_string(to.join("popup.js")).unwrap().starts_with("of an older"));
            let text = fs::read_to_string(to.join("manifest.json")).unwrap();
            for part in text.split('"').filter(|p| [".js", ".html", ".png"].iter().any(|e| p.ends_with(e))) {
                assert!(to.join(part).exists(), "{part}");
            }
            // Everything that is named in it, and nothing that nobody names.
            let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../extension");
            for file in fs::read_dir(source).unwrap().map(|f| f.unwrap().file_name()) {
                let is_manifest = file.to_string_lossy().starts_with("manifest");
                assert!(is_manifest || to.join(&file).exists(), "{file:?}");
            }
            assert!(!text.contains("http"), "it may not reach any site");
            assert_eq!(text.contains(FIREFOX_ID), firefox);
            assert_eq!(text.contains("\"key\""), !firefox, "the key gives the name {CHROMIUM_ID}");
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
