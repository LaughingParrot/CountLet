//! Asks an app where its buttons and texts are, as a screen reader does. Only the kind and the place are read, never a name
//! or a text.

use super::{ask::{Strip, HIGHEST}, program::class};
use countlet_core::{finding::may_ask_for_positions, gaps::{free_beside, height_beside, spare_the_last}};
use windows::{core::w, Win32::{
    Foundation::{HWND, RECT},
    System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
    UI::{
        Accessibility::*,
        WindowsAndMessaging::{FindWindowExW, IsWindowVisible},
    },
}};

/// What counts as content in a title bar.
const CONTENT: [UIA_CONTROLTYPE_ID; 11] = [
    UIA_ButtonControlTypeId,
    UIA_TabItemControlTypeId,
    UIA_EditControlTypeId,
    UIA_TextControlTypeId,
    UIA_ComboBoxControlTypeId,
    UIA_SplitButtonControlTypeId,
    UIA_MenuItemControlTypeId,
    UIA_ImageControlTypeId,
    UIA_HyperlinkControlTypeId,
    UIA_CheckBoxControlTypeId,
    UIA_ListItemControlTypeId,
];
const MOST: i32 = 2000;
/// As wide as a button on the start page of Office, with a little room.
const UNTOLD: f32 = 52.0;

pub fn start() -> Option<IUIAutomation2> {
    let a: IUIAutomation2 = unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }.ok()?;
    unsafe {
        let _ = a.SetConnectionTimeout(1000);
        let _ = a.SetTransactionTimeout(1000);
    }
    Some(a)
}

/// The places of all things of these kinds in a window.
pub fn items(a: &IUIAutomation2, window: HWND, kinds: &[UIA_CONTROLTYPE_ID]) -> windows::core::Result<Vec<RECT>> {
    unsafe {
        let cache = a.CreateCacheRequest()?;
        cache.AddProperty(UIA_BoundingRectanglePropertyId)?;
        cache.SetAutomationElementMode(AutomationElementMode_None)?;
        let mut wanted: Option<IUIAutomationCondition> = None;
        for kind in kinds {
            let one: IUIAutomationCondition = a.CreatePropertyCondition(UIA_ControlTypePropertyId, &kind.0.into())?;
            wanted = Some(match wanted {
                Some(w) => a.CreateOrCondition(&w, &one)?,
                None => one,
            });
        }
        let Some(wanted) = wanted else { return Ok(Vec::new()) };
        let found = a.ElementFromHandle(window)?.FindAllBuildCache(TreeScope_Descendants, &wanted, &cache)?;
        (0..found.Length()?.min(MOST)).map(|i| found.GetElement(i)?.CachedBoundingRectangle()).collect()
    }
}

/// The start page of Office has a feedback button left of the others and tells nobody about it, whichever way it is asked.
fn has_untold_button(window: HWND) -> bool {
    unsafe { FindWindowExW(Some(window), None, w!("FullpageUIHost"), None).is_ok_and(|h| IsWindowVisible(h).as_bool()) }
}

/// The free parts of a title bar, and its height. Nothing if the app does not tell.
pub fn free(a: &IUIAutomation2, window: HWND, s: &Strip) -> Option<(Vec<(i32, i32)>, i32)> {
    if !may_ask_for_positions(&class(window)) {
        return None;
    }
    // It sometimes fails while another app starts.
    let all = items(a, window, &CONTENT).or_else(|_| items(a, window, &CONTENT)).ok()?;
    let in_strip = |r: &&RECT| r.bottom > s.y + 2 && r.top < s.y + s.height - 2 && r.right > r.left && r.bottom > r.top;
    let things: Vec<_> = all.iter().filter(in_strip).map(|r| (r.left - s.x, r.right - s.x)).collect();
    let beside: Vec<_> = all.iter().filter(|r| r.right > r.left && r.right <= s.x + s.end).map(|r| (r.top - s.y, r.bottom - s.y)).collect();
    let height = height_beside(&beside, s.height, (HIGHEST * s.scale) as i32);
    let mut free = free_beside(s.end, s.width, &things)?;
    if has_untold_button(window) {
        spare_the_last(&mut free, (UNTOLD * s.scale) as i32);
    }
    Some((free, height))
}
