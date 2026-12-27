//! Where the mouse and the text cursor are, and which buttons are held. No other key is ever read.

use windows::Win32::{Foundation::*, Graphics::Gdi::ClientToScreen, UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*}};

pub fn cursor() -> (i32, i32) {
    pretend!(|d| d.mouse.get());
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

/// Where the mouse was when the message that is handled now was sent.
pub fn cursor_of_message() -> (i32, i32) {
    pretend!(|d| d.mouse.get());
    let both = unsafe { GetMessagePos() };
    (i32::from(both as u16 as i16), i32::from((both >> 16) as u16 as i16))
}

/// The text cursor of the app in front, if it tells where that is.
pub fn caret() -> Option<(i32, i32)> {
    pretend!(|d| d.caret.get());
    unsafe {
        let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        GetGUIThreadInfo(0, &mut info).ok()?;
        let r = info.rcCaret;
        let mut p = POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 };
        (!info.hwndCaret.is_invalid() && ClientToScreen(info.hwndCaret, &mut p).as_bool()).then_some((p.x, p.y))
    }
}

/// Whether Ctrl and Shift are held. No other key is ever read.
pub fn keys() -> (bool, bool) {
    pretend!(|d| d.keys.get());
    let held = |k: VIRTUAL_KEY| unsafe { GetAsyncKeyState(k.0.into()) } < 0;
    (held(VK_CONTROL), held(VK_SHIFT))
}

/// Whether the main mouse button is down right now.
pub fn button_held() -> bool {
    pretend!(|d| d.button.get());
    unsafe {
        let button = if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON };
        // Behind an app with more rights the first answer is always no. What our own messages told is still right
        // then. It is not enough by itself, because a lock screen can swallow the release.
        is_down(
            GetAsyncKeyState(button.0.into()) < 0,
            // Not whether the mouse is captured: Windows can end that before the release.
            || GetKeyState(VK_LBUTTON.0.into()) < 0,
            super::rights::is_shut_out,
        )
    }
}

/// Whether any mouse button is down, wherever the mouse is.
pub fn any_button_held() -> bool {
    pretend!(|d| d.button.get());
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].into_iter().any(|b| unsafe { GetAsyncKeyState(b.0.into()) } < 0)
}

/// Whether any mouse button is down, or was since the last question: a tap can be over between two looks.
pub fn any_button_touched() -> bool {
    pretend!(|d| d.button.get());
    // All three are asked, because the question also clears what Windows remembers.
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].map(|b| unsafe { GetAsyncKeyState(b.0.into()) }).iter().any(|s| *s != 0)
}

fn is_down(seen: bool, told: impl FnOnce() -> bool, shut_out: impl FnOnce() -> bool) -> bool {
    seen || told() && shut_out()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_button_is_still_held_when_windows_hides_it_behind_task_manager() {
        assert!(is_down(true, || false, || false));
        assert!(is_down(false, || true, || true), "an app with more rights is in front");
        assert!(!is_down(false, || true, || false), "the release was lost");
        assert!(!is_down(false, || false, || true), "released");
    }
}
