//! Whether a program is a game: by the folder where a game shop has put it, or because it has the whole screen for its
//! 3D pictures. Only the path of the program in front is looked at, and nothing about it is saved.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};
use windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
};

/// The shops themselves, and what comes with their games.
const NO_GAMES: [&str; 14] = [
    "steam.exe",
    "steamwebhelper.exe",
    "epicgameslauncher.exe",
    "galaxyclient.exe",
    "eadesktop.exe",
    "ealauncher.exe",
    "ubisoftconnect.exe",
    "upc.exe",
    "riotclientservices.exe",
    "riotclientux.exe",
    "xboxpcapp.exe",
    "wallpaper32.exe",
    "wallpaper64.exe",
    "ui32.exe",
];
/// How far above the program the folder of its game can be.
const DEEP: usize = 8;

/// What was found so far. Folders are read once for each program.
static KNOWN: Mutex<Option<HashMap<PathBuf, bool>>> = Mutex::new(None);
/// The games that were in front since CountLet was opened: file names in lower case, and their names.
static SEEN: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

/// `name` is asked for only once for each game.
pub fn is_game(path: &Path, name: impl FnOnce() -> String) -> bool {
    let known = || KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let found = known().as_ref().and_then(|all| all.get(path)).copied();
    let is = found.unwrap_or_else(|| {
        let is = is_from_shop(path);
        known().get_or_insert_default().insert(path.into(), is);
        is
    });
    let is = is || has_screen() && !is_shop(path);
    if is {
        note(path, name);
    }
    is
}

fn note(path: &Path, name: impl FnOnce() -> String) {
    let exe = file_name(path);
    let seen = || SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    if !exe.is_empty() && !seen().iter().any(|(e, _)| *e == exe) {
        let name = name();
        seen().push((exe, name));
    }
}

/// The games that were seen, as (file name in lower case, name).
pub fn seen() -> Vec<(String, String)> {
    SEEN.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn is_shop(path: &Path) -> bool {
    NO_GAMES.contains(&file_name(path).as_str())
}

/// Every shop leaves its mark in the folder of a game.
fn is_from_shop(path: &Path) -> bool {
    if is_shop(path) {
        return false;
    }
    let folders: Vec<_> = path.ancestors().skip(1).take(DEEP).collect();
    let named = |f: &Path, name: &str| f.file_name().is_some_and(|n| n.eq_ignore_ascii_case(name));
    folders.iter().enumerate().any(|(i, f)| {
        // The game has a folder of its own in that of the shop.
        let holds = i > 0
            && (named(f, "common") && f.parent().is_some_and(|p| named(p, "steamapps"))
                || named(f, "games") && f.parent().is_some_and(|p| named(p, "Ubisoft Game Launcher"))
                || named(f, "Riot Games")
                || named(f, "EA Games"));
        holds || marked(f)
    })
}

fn marked(folder: &Path) -> bool {
    // The root of a drive and the folder for all programs hold more than one game.
    if folder.parent().is_none() {
        return false;
    }
    [".egstore", "MicrosoftGame.config"].iter().any(|m| folder.join(m).exists())
        || folder.join("__Installer").join("installerdata.xml").exists()
        || std::fs::read_dir(folder).is_ok_and(|files| {
            files.flatten().any(|f| {
                let name = f.file_name().to_string_lossy().to_lowercase();
                name.starts_with("goggame-") && name.ends_with(".info")
            })
        })
}

/// A program draws 3D pictures with the screen for itself, as games do in full screen.
fn has_screen() -> bool {
    unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN)
}

/// Windows was told that the user presents something.
pub fn is_presenting() -> bool {
    unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| s == QUNS_PRESENTATION_MODE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn games_are_known_by_the_marks_of_their_shops() {
        let root = std::env::temp_dir().join(format!("countlet-games-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let file = |path: &str| {
            let p = root.join(path);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, "").unwrap();
            p
        };
        file("Epic/Rocket/.egstore/a.manifest");
        file("GOG/Old/goggame-123.info");
        file("Xbox/Halo/Content/MicrosoftGame.config");
        file("EA/Ball/__Installer/installerdata.xml");
        for game in [
            "Steam/steamapps/common/Some Game/bin/win64/game.exe",
            "Epic/Rocket/Binaries/Win64/rocket.exe",
            "GOG/Old/old.exe",
            "Xbox/Halo/Content/halo.exe",
            "EA/Ball/ball.exe",
            "Riot Games/Some/some.exe",
        ] {
            assert!(is_from_shop(&file(game)), "{game}");
        }
        for other in [
            "Steam/steam.exe",
            "Steam/steamapps/common/steamwebhelper.exe",
            "Steam/steamapps/common/loose.exe",
            "Epic/EpicGamesLauncher.exe",
            "Riot Games/Riot Client/RiotClientServices.exe",
            "Programs/Editor/editor.exe",
            "common/app/app.exe",
        ] {
            assert!(!is_from_shop(&file(other)), "{other}");
        }
        assert!(!is_from_shop(Path::new("")) && !is_from_shop(Path::new("game.exe")));
        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn a_game_is_named_once() {
        let mut asked = 0;
        for _ in 0..2 {
            note(Path::new("C:\\x\\A Test Game.exe"), || {
                asked += 1;
                "A Test Game".into()
            });
        }
        assert_eq!(asked, 1);
        assert!(seen().contains(&("a test game.exe".into(), "A Test Game".into())));
    }
}
