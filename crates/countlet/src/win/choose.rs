//! Asks for a file with the window that Windows has for that. The window would stop the thread that opens it, so it
//! gets one of its own, and the answer comes as news.

use super::{
    hub::{tell, News},
    program::{file_name_of, name_of_file},
};
use crate::usage::store::KnownApp;
use std::path::PathBuf;
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        Foundation::HWND,
        System::Com::*,
        UI::Shell::{Common::COMDLG_FILTERSPEC, FileOpenDialog, IFileOpenDialog, FOS_FILEMUSTEXIST, SIGDN_FILESYSPATH},
    },
};

pub const NO_APP: &str = "Choose an app file that ends in .exe";

/// What to ask for.
pub struct Wanted {
    pub title: PCWSTR,
    pub kind: PCWSTR,
    /// Such as `*.wav;*.mp3`.
    pub files: PCWSTR,
    /// Whether other files may be chosen too.
    pub others: bool,
}

pub struct Com(bool);

impl Com {
    pub fn start(kind: COINIT) -> Self {
        Com(unsafe { CoInitializeEx(None, kind) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

/// Waits for the user. Nothing if they cancel. A shortcut gives the file that it leads to.
pub fn file(owner: HWND, wanted: &Wanted) -> Option<PathBuf> {
    let _com = Com::start(COINIT_APARTMENTTHREADED);
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let types = [
            COMDLG_FILTERSPEC { pszName: wanted.kind, pszSpec: wanted.files },
            COMDLG_FILTERSPEC { pszName: w!("All files"), pszSpec: w!("*.*") },
        ];
        let _ = dialog.SetFileTypes(&types[..if wanted.others { 2 } else { 1 }]);
        let _ = dialog.SetTitle(wanted.title);
        let _ = dialog.SetOptions(dialog.GetOptions().unwrap_or_default() | FOS_FILEMUSTEXIST);
        // Also fails when the user cancels.
        dialog.Show(Some(owner)).ok()?;
        let path = dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let text = path.to_string();
        CoTaskMemFree(Some(path.0 as *const _));
        text.ok().map(PathBuf::from)
    }
}

/// Lets the user show an app to CountLet. `News::AppChosen` brings it.
pub fn app(owner: HWND) -> bool {
    pretend!(|d| {
        d.chooses.set(d.chooses.get() + 1);
        true
    });
    let owner = owner.0 as usize;
    let work = move || {
        let wanted = Wanted { title: w!("Choose an app"), kind: w!("Apps"), files: w!("*.exe;*.lnk"), others: false };
        if let Some(path) = file(HWND(owner as *mut _), &wanted) {
            tell(News::AppChosen(app_of(path)));
        }
    };
    std::thread::Builder::new().spawn(work).is_ok()
}

/// Lets the user mix a colour, beginning with this one. `News::ColourChosen` brings it.
pub fn colour(owner: HWND, now: [u8; 3]) -> bool {
    pretend!(|d| {
        d.chooses.set(d.chooses.get() + 1);
        true
    });
    let owner = owner.0 as usize;
    let work = move || {
        use windows::Win32::{Foundation::COLORREF, UI::Controls::Dialogs::*};
        // The colours of the user's own row in that window. It wants room for them.
        let mut own = [COLORREF(0x00ff_ffff); 16];
        let mut c = CHOOSECOLORW {
            lStructSize: size_of::<CHOOSECOLORW>() as u32,
            hwndOwner: HWND(owner as *mut _),
            rgbResult: COLORREF(u32::from_le_bytes([now[0], now[1], now[2], 0])),
            lpCustColors: own.as_mut_ptr(),
            Flags: CC_RGBINIT | CC_FULLOPEN | CC_ANYCOLOR,
            ..Default::default()
        };
        if unsafe { ChooseColorW(&mut c) }.as_bool() {
            let [r, g, b, _] = c.rgbResult.0.to_le_bytes();
            tell(News::ColourChosen([r, g, b]));
        }
    };
    std::thread::Builder::new().spawn(work).is_ok()
}

fn app_of(path: PathBuf) -> Result<KnownApp, &'static str> {
    let exe = file_name_of(&path).filter(|n| n.to_lowercase().ends_with(".exe")).ok_or(NO_APP)?;
    Ok(KnownApp { name: name_of_file(&exe, &path), exe })
}

/// Asks where a table can be saved. `News::PlaceChosen` brings it.
pub fn place_for_table(owner: HWND, name: &str) -> bool {
    pretend!(|d| {
        d.chooses.set(d.chooses.get() + 1);
        true
    });
    let (owner, name) = (owner.0 as usize, name.to_owned());
    let work = move || {
        if let Some(path) = place(HWND(owner as *mut _), &name) {
            tell(News::PlaceChosen(path));
        }
    };
    std::thread::Builder::new().spawn(work).is_ok()
}

/// Waits for the user. The answer is a path that they have agreed to replace.
fn place(owner: HWND, name: &str) -> Option<PathBuf> {
    use windows::Win32::UI::Shell::{FileSaveDialog, IFileSaveDialog};
    let _com = Com::start(COINIT_APARTMENTTHREADED);
    unsafe {
        let dialog: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let _ = dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("Table (CSV)"), pszSpec: w!("*.csv") }]);
        let _ = dialog.SetDefaultExtension(w!("csv"));
        let _ = dialog.SetFileName(&HSTRING::from(name));
        dialog.Show(Some(owner)).ok()?;
        let path = dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let text = path.to_string();
        CoTaskMemFree(Some(path.0 as *const _));
        text.ok().map(PathBuf::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_apps_can_be_chosen() {
        assert_eq!(app_of("C:\\a\\notes.txt".into()), Err(NO_APP));
        assert_eq!(app_of("C:\\".into()), Err(NO_APP));
        let made_up = app_of("C:\\no such folder\\My Game.EXE".into()).unwrap();
        assert_eq!((made_up.exe.as_str(), made_up.name.as_str()), ("My Game.EXE", "My Game"));
        let explorer = app_of("C:\\Windows\\explorer.exe".into()).unwrap();
        assert_eq!(explorer.name, "File Explorer");
    }
}
