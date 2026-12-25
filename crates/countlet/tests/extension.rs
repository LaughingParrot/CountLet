//! The scripts of the browser extension, in the browser that every Windows has. It opens no window and no website,
//! and has a folder of its own. What the extension must do is in `extension/checks.js`.

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const FILES: [(&str, &str); 7] = [
    ("pages.js", include_str!("../../../extension/pages.js")),
    ("question.js", include_str!("../../../extension/question.js")),
    ("background.js", include_str!("../../../extension/background.js")),
    ("popup.html", include_str!("../../../extension/popup.html")),
    ("popup.js", include_str!("../../../extension/popup.js")),
    ("chat.js", include_str!("../../../extension/chat.js")),
    ("insert.js", include_str!("../../../extension/insert.js")),
];

fn edge() -> Option<PathBuf> {
    ["ProgramFiles(x86)", "ProgramFiles"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|f| Path::new(&f).join(r"Microsoft\Edge\Application\msedge.exe"))
        .find(|f| f.exists())
}

#[test]
fn the_extension_in_a_browser() {
    let Some(edge) = edge() else {
        eprintln!("left out, because Edge is not here");
        return;
    };
    let folder = std::env::temp_dir().join(format!("countlet extension {}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    // Inside a script, "</" would end it.
    let files = serde_json::to_string(&FILES.into_iter().collect::<std::collections::HashMap<_, _>>()).unwrap();
    let page = format!(
        "<!doctype html><meta charset=utf-8><body><script>const files = {};\n{}\n{}</script>",
        files.replace("</", "<\\/"),
        include_str!("extension/browser.js"),
        include_str!("extension/checks.js").replace("</", "<\\/"),
    );
    let file = folder.join("checks.html");
    fs::write(&file, page).unwrap();
    let done = Command::new(edge)
        .args(["--headless=new", "--disable-gpu", "--no-first-run", "--disable-extensions", "--disable-background-networking"])
        .args(["--disable-component-update", "--disable-sync", "--virtual-time-budget=60000", "--dump-dom"])
        .arg(format!("--user-data-dir={}", folder.join("user").display()))
        .arg(&file)
        .stderr(Stdio::null())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&done.stdout).into_owned();
    // The browser may hold its files for a moment longer.
    let _ = fs::remove_dir_all(&folder);
    let said = said.split_once("<pre id=\"said\">").and_then(|(_, rest)| rest.split_once("</pre>")).map(|(s, _)| s);
    let said = said.expect("the checks did not come to their end");
    println!("{said}");
    assert!(said.contains("checked ") && !said.contains("FAILED"), "\n{said}");
}
