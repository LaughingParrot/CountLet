//! Reads the title of a window, and the page box of SumatraPDF.

use countlet_core::files::page_of;
use windows::{
    core::BOOL,
    Win32::{
        Foundation::{HWND, LPARAM, RECT, WPARAM},
        UI::WindowsAndMessaging::{
            EnumChildWindows, GetClassNameW, GetWindowRect, GetWindowTextW, IsWindowVisible, SendMessageTimeoutW,
            SMTO_ABORTIFHUNG, WM_GETTEXT,
        },
    },
};

/// A program that does not answer must not hold up the timeline.
const PATIENCE_MS: u32 = 100;

pub fn title(window: HWND) -> String {
    let mut text = [0u16; 1024];
    let len = unsafe { GetWindowTextW(window, &mut text) };
    String::from_utf16_lossy(text.get(..len.max(0) as usize).unwrap_or_default())
}

/// A box with text inside another program's window.
struct Part {
    edit: bool,
    text: String,
    place: RECT,
}

pub fn sumatra_page(window: HWND) -> Option<u32> {
    unsafe extern "system" fn each(child: HWND, parts: LPARAM) -> BOOL {
        let parts = &mut *(parts.0 as *mut Vec<Part>);
        let mut class = [0u16; 16];
        let len = GetClassNameW(child, &mut class).max(0) as usize;
        let class = String::from_utf16_lossy(class.get(..len).unwrap_or_default());
        let edit = class == "Edit";
        if (edit || class == "Static") && IsWindowVisible(child).as_bool() {
            let mut place = RECT::default();
            let _ = GetWindowRect(child, &mut place);
            parts.extend(text_inside(child).map(|text| Part { edit, text, place }));
        }
        true.into()
    }
    let mut parts: Vec<Part> = Vec::new();
    unsafe {
        let _ = EnumChildWindows(Some(window), Some(each), LPARAM(&mut parts as *mut _ as isize));
    }
    page_in(&parts)
}

/// The search box can hold a number too, so the box just left of the number of pages counts.
fn page_in(parts: &[Part]) -> Option<u32> {
    let total = parts.iter().find(|p| !p.edit && p.text.trim_start().starts_with('/'))?;
    let edit = parts
        .iter()
        .filter(|p| p.edit && p.place.left < total.place.left)
        .filter(|p| p.place.top < total.place.bottom && total.place.top < p.place.bottom)
        .max_by_key(|p| p.place.left)?;
    page_of(&edit.text, &total.text)
}

fn text_inside(window: HWND) -> Option<String> {
    let mut text = [0u16; 64];
    let mut len = 0usize;
    let answered = unsafe {
        SendMessageTimeoutW(
            window,
            WM_GETTEXT,
            WPARAM(text.len()),
            LPARAM(text.as_mut_ptr() as isize),
            SMTO_ABORTIFHUNG,
            PATIENCE_MS,
            Some(&mut len),
        )
    };
    (answered.0 != 0).then(|| String::from_utf16_lossy(text.get(..len).unwrap_or_default()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_box_is_left_of_the_number_of_pages() {
        let part = |edit, text: &str, left, top| Part {
            edit,
            text: text.into(),
            place: RECT { left, top, right: left + 40, bottom: top + 20 },
        };
        let total = || part(false, " / 40", 100, 0);
        assert_eq!(page_in(&[part(true, "7", 200, 0), part(true, "3", 50, 2), total()]), Some(3));
        assert_eq!(page_in(&[part(true, "7", 200, 0), total()]), None);
        assert_eq!(page_in(&[part(true, "7", 50, 300), total()]), None);
        assert_eq!(page_in(&[part(true, "3", 50, 0), part(false, "Page:", 0, 0)]), None);
        assert_eq!(page_in(&[]), None);
    }
}
