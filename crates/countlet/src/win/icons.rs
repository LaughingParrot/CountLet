//! The icons of apps for the usage report. They come from the programs on this computer and are kept only while the
//! report is open. Nothing is loaded from the internet.

use super::{
    com::Com,
    hub::{self, News},
    program,
};
use crate::usage::store::KnownApp;
use std::{collections::HashMap, ffi::c_void, path::Path, thread::Builder};
use windows::{
    core::{Interface, HSTRING, PCWSTR},
    Win32::{
        Foundation::{PROPERTYKEY, SIZE},
        Graphics::Gdi::{DeleteObject, GetDC, GetDIBits, ReleaseDC, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, HBITMAP},
        System::{
            Com::CoTaskMemFree,
            Registry::{RegGetValueW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ},
        },
        UI::{
            Shell::{
                BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, IShellItem2, IShellItemImageFactory,
                SHGetKnownFolderItem, KF_FLAG_DEFAULT, SIGDN_NORMALDISPLAY, SIIGBF_ICONONLY,
            },
            WindowsAndMessaging::{DestroyIcon, GetIconInfo, PrivateExtractIconsW, HICON, ICONINFO},
        },
    },
};

/// Sharp up to a scale of 200%.
const SIDE: i32 = 40;
/// The file that an entry of the Start menu opens.
const TARGET: PROPERTYKEY =
    PROPERTYKEY { fmtid: windows::core::GUID::from_u128(0xb9b4b3fc_2b51_4a42_b5d8_324146afcf25), pid: 2 };
/// Far more than anybody has in the Start menu.
const MOST_ENTRIES: usize = 2000;

/// `SIDE` by `SIDE` points of red, green, blue and how much covers what is below. The colours are multiplied by that.
#[derive(Clone, PartialEq)]
pub struct Icon(pub Vec<u8>);

impl std::fmt::Debug for Icon {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Icon")
    }
}

impl Icon {
    pub fn picture(&self) -> slint::Image {
        let side = SIDE as u32;
        slint::Image::from_rgba8_premultiplied(slint::SharedPixelBuffer::clone_from_slice(&self.0, side, side))
    }
}

/// Looks for the icons of these apps in the background. The answer comes as `News::Icons`, with nothing for an app that
/// was not found.
pub fn look_for(apps: Vec<KnownApp>) {
    pretend!(|d| {
        d.icons_wanted.borrow_mut().extend(apps.iter().map(|a| a.exe.clone()));
        let one = Icon([0, 99, 0, 255].repeat((SIDE * SIDE) as usize));
        hub::tell(News::Icons(apps.into_iter().map(|a| (a.exe.to_lowercase(), (a.name != "Gone").then(|| one.clone()))).collect()));
    });
    // Without a thread there are only letters.
    let _ = Builder::new().name("icons".into()).spawn(move || hub::tell(News::Icons(find(&apps))));
}

fn find(apps: &[KnownApp]) -> Vec<(String, Option<Icon>)> {
    let _com = Com::shared();
    let menu = start_menu();
    let one = |a: &KnownApp| {
        let exe = a.exe.to_lowercase();
        let entry = || menu.by_file.get(&exe).or_else(|| menu.by_name.get(&a.name.to_lowercase()));
        let icon = entry()
            .and_then(Entry::icon)
            .or_else(|| program::path_of(&exe).and_then(|p| in_file(&p)))
            .or_else(|| registered(&exe).and_then(|p| in_file(Path::new(&p))));
        (exe, icon)
    };
    apps.iter().map(one).collect()
}

#[derive(Clone)]
struct Entry {
    item: IShellItem,
    file: Option<String>,
}

impl Entry {
    fn icon(&self) -> Option<Icon> {
        self.file.as_deref().and_then(|f| in_file(Path::new(f))).or_else(|| of_item(&self.item))
    }
}

/// What the Start menu has, by the file that it opens and by the name that it shows, in lower case.
#[derive(Default)]
struct StartMenu {
    by_file: HashMap<String, Entry>,
    by_name: HashMap<String, Entry>,
}

fn start_menu() -> StartMenu {
    let mut menu = StartMenu::default();
    let all = unsafe {
        SHGetKnownFolderItem::<IShellItem>(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)
            .and_then(|folder| folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems))
    };
    let Ok(all) = all else { return menu };
    for _ in 0..MOST_ENTRIES {
        let mut next = [None];
        let _ = unsafe { all.Next(&mut next, None) };
        let [Some(item)] = next else { break };
        let file = item.cast::<IShellItem2>().ok().and_then(|i| unsafe { i.GetString(&TARGET) }.ok()).and_then(taken);
        let file = file.filter(|f| f.to_lowercase().ends_with(".exe"));
        let name = unsafe { item.GetDisplayName(SIGDN_NORMALDISPLAY) }.ok().and_then(taken);
        let e = Entry { item, file };
        if let Some(exe) = e.file.as_deref().and_then(|f| program::file_name_of(Path::new(f))) {
            menu.by_file.entry(exe.to_lowercase()).or_insert_with(|| e.clone());
        }
        if let Some(name) = name {
            menu.by_name.entry(name.to_lowercase()).or_insert(e);
        }
    }
    menu
}

/// The text, whose memory goes back to Windows.
fn taken(text: windows::core::PWSTR) -> Option<String> {
    let copy = unsafe { text.to_string() }.ok();
    unsafe { CoTaskMemFree(Some(text.0 as *const c_void)) };
    copy
}

/// Where a program has told Windows that it is.
fn registered(exe: &str) -> Option<String> {
    let key = HSTRING::from(format!("Software\\Microsoft\\Windows\\CurrentVersion\\App Paths\\{exe}"));
    [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].into_iter().find_map(|root| {
        let mut text = [0u16; 512];
        let mut size = size_of_val(&text) as u32;
        let out = Some(text.as_mut_ptr().cast());
        unsafe { RegGetValueW(root, &key, PCWSTR::null(), RRF_RT_REG_SZ, None, out, Some(&mut size)) }.is_ok().then(|| {
            let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
            String::from_utf16_lossy(&text[..end]).trim_matches('"').to_owned()
        })
    })
}

/// The first icon in a program file. This only reads the file.
fn in_file(path: &Path) -> Option<Icon> {
    let mut name = [0u16; 260];
    let text: Vec<u16> = path.to_str()?.encode_utf16().collect();
    // The last place stays 0, which ends the text.
    name[..259].get_mut(..text.len())?.copy_from_slice(&text);
    let mut found = [HICON::default()];
    let count = unsafe { PrivateExtractIconsW(&name, 0, SIDE, SIDE, Some(&mut found), None, 0) };
    if count == 0 || count == u32::MAX || found[0].is_invalid() {
        return None;
    }
    let icon = of_handle(found[0]);
    let _ = unsafe { DestroyIcon(found[0]) };
    icon
}

fn of_handle(h: HICON) -> Option<Icon> {
    let mut parts = ICONINFO::default();
    unsafe { GetIconInfo(h, &mut parts) }.ok()?;
    let (colours, mask) = (points(parts.hbmColor), points(parts.hbmMask));
    let _ = unsafe { (DeleteObject(parts.hbmColor.into()), DeleteObject(parts.hbmMask.into())) };
    let mut p = colours?;
    if p.iter().all(|c| c[3] == 0) {
        // An old one. Its mask is black where it covers.
        for (c, m) in p.iter_mut().zip(mask?) {
            c[3] = if m[0] == 0 { 255 } else { 0 };
        }
    }
    for c in &mut p {
        let all = u16::from(c[3]);
        c[..3].iter_mut().for_each(|v| *v = (u16::from(*v) * all / 255) as u8);
    }
    Some(Icon(p.into_flattened()))
}

/// For apps from the Store, whose program files have no icon.
fn of_item(item: &IShellItem) -> Option<Icon> {
    let factory: IShellItemImageFactory = item.cast().ok()?;
    let bitmap = unsafe { factory.GetImage(SIZE { cx: SIDE, cy: SIDE }, SIIGBF_ICONONLY) }.ok()?;
    let p = points(bitmap);
    let _ = unsafe { DeleteObject(bitmap.into()) };
    // Colours that are brighter than what covers would not be allowed.
    let fine = |mut c: [u8; 4]| {
        (0..3).for_each(|i| c[i] = c[i].min(c[3]));
        c
    };
    Some(Icon(p?.into_iter().flat_map(fine).collect()))
}

/// The points of a bitmap from the top, or nothing if it has another size.
fn points(b: HBITMAP) -> Option<Vec<[u8; 4]>> {
    if b.is_invalid() {
        return None;
    }
    let mut p = vec![[0u8; 4]; (SIDE * SIDE) as usize];
    let header = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: SIDE,
        biHeight: -SIDE,
        biPlanes: 1,
        biBitCount: 32,
        ..Default::default()
    };
    let mut info = BITMAPINFO { bmiHeader: header, ..Default::default() };
    let lines = unsafe {
        let screen = GetDC(None);
        let lines = GetDIBits(screen, b, 0, SIDE as u32, Some(p.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
        ReleaseDC(None, screen);
        lines
    };
    // Windows gives blue first.
    p.iter_mut().for_each(|c| c.swap(0, 2));
    (lines == SIDE).then_some(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_have_an_icon_and_made_up_ones_do_not() {
        let app = |exe: &str| KnownApp { exe: exe.into(), name: exe.into() };
        let found = find(&[app("Explorer.exe"), app("no such program.exe")]);
        assert_eq!((found[0].0.as_str(), found[1].1.is_none()), ("explorer.exe", true));
        let icon = in_file(Path::new("C:\\Windows\\explorer.exe")).unwrap();
        assert_eq!(icon.0.len(), (SIDE * SIDE * 4) as usize);
        let c = icon.0.as_chunks::<4>().0;
        assert!(c.iter().any(|c| c[3] == 255) && c.iter().any(|c| c[3] == 0), "a shape on nothing");
        assert!(c.iter().all(|c| c[..3].iter().all(|v| *v <= c[3])));
        assert!(in_file(Path::new(&"x".repeat(400))).is_none(), "too long a path");
    }

    /// `cargo test -p countlet icons_of_the_start_menu -- --ignored`
    #[test]
    #[ignore = "looks at the Start menu of this computer"]
    fn icons_of_the_start_menu() {
        let _com = Com::shared();
        let started = std::time::Instant::now();
        let menu = start_menu();
        let with = menu.by_name.values().filter(|e| e.icon().is_some()).count();
        println!("{} of {} have an icon, {:?}", with, menu.by_name.len(), started.elapsed());
        assert!(with * 10 >= menu.by_name.len() * 9);
    }
}
