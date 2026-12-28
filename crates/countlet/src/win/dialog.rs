//! Window behaviour of the settings window: dragging it by its header, sizing it by its edges, and recording a shortcut.
//! The windows of the installer are only dragged.

use super::hub::{tell, News};
use countlet_core::hotkey::Hotkey;
use std::cell::Cell;
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::ScreenToClient,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        HiDpi::GetDpiForWindow,
        Input::KeyboardAndMouse::*,
        Shell::{DefSubclassProc, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

/// Sizes of the parts of the header, before display scaling.
const NAME: i32 = 56;
const BANNER: i32 = 100;
/// The buttons of the timer, from the right, and the buttons of the window above them.
const BUTTONS: i32 = 160;
const WINDOW_BUTTONS: (i32, i32) = (132, 34);
/// How far from an edge the mouse takes hold of it, and from a corner of both edges.
const EDGE: i32 = 5;
const CORNER: i32 = 12;
/// The upper edge of a small window, and the cross at its right end.
const TOP: i32 = 60;
const CROSS: i32 = 56;

/// A key and the time in milliseconds when it was last seen down.
type Held = Option<(u16, u32)>;
/// Windows repeats a held key after one second at most. A longer silence means its release was lost,
/// for example to the lock screen.
const RELEASE_LOST: u32 = 1200;

/// What moves about in the header, before display scaling. Places are left, top, width and height.
#[derive(Clone, Copy)]
struct Header {
    /// The width of the menu on the left.
    menu: i32,
    /// The working TickLet.
    face: [i32; 4],
    star: [i32; 4],
}

thread_local! {
    static HOOK: Cell<Option<HHOOK>> = const { Cell::new(None) };
    static RECORDING: Cell<bool> = const { Cell::new(false) };
    /// The recorded key until it is released, so holding it does not also run the new shortcut.
    static HELD: Cell<Held> = const { Cell::new(None) };
    static HEADER: Cell<Header> = const { Cell::new(Header { menu: 232, face: [0; 4], star: [0; 4] }) };
}

/// Receives key presses only between `record(true)` and `record(false)`.
/// A plain key message is not enough: a shortcut owned by another app never arrives as one.
pub fn record(on: bool) {
    RECORDING.set(on);
    pretend!(|d| drop(d));
    if on && HOOK.get().is_none() {
        let hook = unsafe {
            let me = GetModuleHandleW(None).unwrap_or_default();
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), Some(me.into()), 0)
        };
        HOOK.set(hook.ok());
    } else if !on && HELD.get().is_none() {
        unhook();
    }
}

fn unhook() {
    if let Some(h) = HOOK.take() {
        let _ = unsafe { UnhookWindowsHookEx(h) };
    }
}

unsafe extern "system" fn on_key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let (key, time) = unsafe {
            let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
            (k.vkCode as u16, k.time)
        };
        let down = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        match judge(HELD.get(), key, down, RECORDING.get(), time) {
            Verdict::Pass => {}
            Verdict::Swallow => {
                HELD.set(Some((key, time)));
                return LRESULT(1);
            }
            Verdict::Take => {
                HELD.set(Some((key, time)));
                tell(News::Key(pressed(key)));
                return LRESULT(1);
            }
            Verdict::Forget => {
                HELD.set(None);
                if !RECORDING.get() {
                    unhook();
                }
            }
        }
    }
    unsafe { CallNextHookEx(None, code, w, l) }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verdict {
    /// Not ours: other apps get the key.
    Pass,
    /// A repeat of the recorded key, which nobody should see.
    Swallow,
    /// Record it.
    Take,
    /// The recorded key is no longer held. Other apps get this event.
    Forget,
}

fn judge(held: Held, key: u16, down: bool, recording: bool, time: u32) -> Verdict {
    let same = held.filter(|h| h.0 == key);
    match same {
        Some(_) if !down => Verdict::Forget,
        Some((_, seen)) if time.wrapping_sub(seen) <= RELEASE_LOST => Verdict::Swallow,
        _ if down && recording && !is_modifier(key) => Verdict::Take,
        // A new press ends the repeats of the old key, so there is nothing left to keep away.
        _ if down && held.is_some() && !recording => Verdict::Forget,
        _ => Verdict::Pass,
    }
}

/// Ctrl, Alt, Shift, Win, and the lock keys, which must keep working.
fn is_modifier(key: u16) -> bool {
    matches!(key, 0x10..=0x12 | 0x14 | 0x5B | 0x5C | 0x90 | 0x91 | 0xA0..=0xA5)
}

pub fn attach(h: HWND) {
    let _ = unsafe { SetWindowSubclass(h, Some(on_message), 2, 0) };
}

/// For a small window without a frame: its upper edge moves it, except for the cross on the right.
pub fn move_by_top(h: HWND) {
    let _ = unsafe { SetWindowSubclass(h, Some(on_top), 3, 0) };
}

/// The working TickLet takes the mouse for itself.
pub fn keep_free(face: [f32; 4]) {
    HEADER.set(Header { face: face.map(|v| v.round() as i32), ..HEADER.get() });
}

/// So does the star beside the name, in a menu of this width.
pub fn menu_placed(width: f32, star: [f32; 4]) {
    HEADER.set(Header { menu: width.round() as i32, star: star.map(|v| v.round() as i32), ..HEADER.get() });
}

/// Where the working TickLet is in the settings.
pub fn face() -> [i32; 4] {
    HEADER.get().face
}

pub fn menu_width() -> f32 {
    HEADER.get().menu as f32
}

/// The empty parts of the header: beside the name, and the banner without its buttons.
fn in_header((x, y): (i32, i32), width: i32, header: Header) -> bool {
    let on = |[left, top, w, h]: [i32; 4]| (left..left + w).contains(&x) && (top..top + h).contains(&y);
    if x < 0 || y < 0 || on(header.face) || on(header.star) {
        false
    } else if x < header.menu {
        y < NAME
    } else {
        let buttons = if y < WINDOW_BUTTONS.1 { WINDOW_BUTTONS.0 } else { BUTTONS };
        y < BANNER && x < width - buttons
    }
}

/// The edge or corner of a window of this size that the mouse takes hold of.
fn edge_at((x, y): (i32, i32), (w, h): (i32, i32)) -> Option<u32> {
    let near = |n: i32, size: i32, reach: i32| if n < reach { -1 } else { i32::from(n >= size - reach) };
    if near(x, w, EDGE) == 0 && near(y, h, EDGE) == 0 {
        return None;
    }
    Some(match (near(x, w, CORNER), near(y, h, CORNER)) {
        (-1, -1) => HTTOPLEFT,
        (1, -1) => HTTOPRIGHT,
        (-1, 1) => HTBOTTOMLEFT,
        (1, 1) => HTBOTTOMRIGHT,
        (-1, _) => HTLEFT,
        (1, _) => HTRIGHT,
        (_, -1) => HTTOP,
        _ => HTBOTTOM,
    })
}

/// Where the mouse is in the window, and how large that is, before display scaling.
fn inside(h: HWND, l: LPARAM) -> ((i32, i32), (i32, i32)) {
    let (mut p, mut r) = (POINT { x: l.0 as i16 as i32, y: (l.0 >> 16) as i16 as i32 }, RECT::default());
    let scaled = |n: i32| n * 96 / (unsafe { GetDpiForWindow(h) } as i32).max(1);
    unsafe {
        let _ = ScreenToClient(h, &mut p);
        let _ = GetClientRect(h, &mut r);
    }
    ((scaled(p.x), scaled(p.y)), (scaled(r.right), scaled(r.bottom)))
}

fn on_top_edge((x, y): (i32, i32), width: i32) -> bool {
    (0..TOP).contains(&y) && (0..width - CROSS).contains(&x)
}

/// What Windows does with the mouse at this place, if it is not for the contents.
fn handle_at(h: HWND, l: LPARAM) -> Option<u32> {
    let (at, size) = inside(h, l);
    let edge = if unsafe { IsZoomed(h) }.as_bool() { None } else { edge_at(at, size) };
    edge.or_else(|| in_header(at, size.0, HEADER.get()).then_some(HTCAPTION))
}

fn pressed(key: u16) -> Hotkey {
    let held = |k: VIRTUAL_KEY| unsafe { GetAsyncKeyState(k.0.into()) } < 0;
    Hotkey {
        ctrl: held(VK_CONTROL),
        alt: held(VK_MENU),
        shift: held(VK_SHIFT),
        win: held(VK_LWIN) || held(VK_RWIN),
        key,
    }
}

unsafe extern "system" fn on_message(h: HWND, msg: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    match msg {
        WM_NCHITTEST => {
            if let Some(part) = handle_at(h, l) {
                return LRESULT(part as isize);
            }
        }
        WM_KILLFOCUS if RECORDING.get() => tell(News::KeysLost),
        _ => {}
    }
    unsafe { DefSubclassProc(h, msg, w, l) }
}

unsafe extern "system" fn on_top(h: HWND, msg: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    if msg == WM_NCHITTEST {
        let (at, size) = inside(h, l);
        if on_top_edge(at, size.0) {
            return LRESULT(HTCAPTION as isize);
        }
    }
    unsafe { DefSubclassProc(h, msg, w, l) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_window_moves_by_its_upper_edge_but_not_by_its_cross() {
        for (at, want) in [((0, 0), true), ((300, 59), true), ((503, 20), true), ((504, 20), false), ((300, 60), false), ((-1, 5), false)] {
            assert_eq!(on_top_edge(at, 560), want, "{at:?}");
        }
    }

    #[test]
    fn a_recorded_key_is_kept_until_released_and_a_lost_release_does_no_harm() {
        use Verdict::*;
        const A: u16 = 0x41;
        const B: u16 = 0x42;
        const CTRL: u16 = 0xA2;
        let held = Some((A, 1000));
        for (what, held, key, down, recording, time, want) in [
            ("typing is never touched", None, A, true, false, 1000, Pass),
            ("a key is recorded", None, A, true, true, 1000, Take),
            ("Ctrl alone is not", None, CTRL, true, true, 1000, Pass),
            ("releases pass", None, A, false, true, 1000, Pass),
            ("holding the key repeats nothing", held, A, true, false, 2000, Swallow),
            ("also while recording again", held, A, true, true, 1030, Swallow),
            ("its release ends it", held, A, false, false, 1100, Forget),
            ("the same key much later is new", held, A, true, false, 2300, Forget),
            ("and can be recorded", held, A, true, true, 2300, Take),
            ("another key ends the repeats", held, B, true, false, 1100, Forget),
            ("another key can be recorded", held, B, true, true, 1100, Take),
            ("Ctrl after it passes", held, CTRL, true, true, 1100, Pass),
            ("the clock of Windows starts again", Some((A, u32::MAX - 10)), A, true, false, 20, Swallow),
        ] {
            assert_eq!(judge(held, key, down, recording, time), want, "{what}");
        }
    }

    #[test]
    fn the_edges_and_corners_size_the_window() {
        for (at, want) in [
            ((0, 300), Some(HTLEFT)),
            ((859, 300), Some(HTRIGHT)),
            ((400, 2), Some(HTTOP)),
            ((400, 688), Some(HTBOTTOM)),
            ((2, 10), Some(HTTOPLEFT)),
            ((850, 688), Some(HTBOTTOMRIGHT)),
            ((857, 3), Some(HTTOPRIGHT)),
            ((8, 687), Some(HTBOTTOMLEFT)),
            ((10, 10), None),    // near a corner, but on no edge
            ((840, 17), None),   // close
            ((400, 300), None),
        ] {
            assert_eq!(edge_at(at, (860, 690)), want, "{at:?}");
        }
    }

    #[test]
    fn header_drags_but_its_controls_do_not() {
        let wide = Header { menu: 232, face: [264, 35, 130, 44], star: [114, 17, 110, 22] };
        for (at, want) in [
            ((270, 57), false),  // TickLet
            ((393, 78), false),
            ((394, 57), true),   // beside it
            ((270, 20), true),   // the strip above it
            ((60, 28), true),   // the name
            ((90, 92), false),  // General
            ((400, 60), true),  // the status text
            ((750, 60), false), // pause
            ((715, 12), true),   // the strip above it
            ((735, 12), false),  // minimize
            ((150, 28), false),  // the star
            ((840, 17), false), // close
            ((400, 120), false),
        ] {
            assert_eq!(in_header(at, 860, wide), want, "{at:?}");
        }
        let narrow = Header { menu: 52, face: [84, 35, 130, 44], star: [14, 42, 24, 22] };
        for (at, want) in [((26, 52), false), ((26, 28), true), ((30, 90), false), ((60, 90), true), ((100, 57), false)] {
            assert_eq!(in_header(at, 640, narrow), want, "narrow {at:?}");
        }
    }
}
