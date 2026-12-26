//! The last way to find free space, and only if the user has allowed it: looks at the few places where TickLet could sit,
//! never at the whole bar. The picture exists in one piece of memory that Windows may not write to the disk, is turned
//! into yes or no at once, and is then overwritten.

use super::program::owner;
use countlet_core::geometry::Rect;
use std::ffi::c_void;
use windows::Win32::{
    Foundation::{HWND, POINT},
    Graphics::Gdi::*,
    System::{
        ErrorReporting::{WerRegisterExcludedMemoryBlock, WerUnregisterExcludedMemoryBlock},
        Memory::{VirtualLock, VirtualUnlock},
    },
    UI::WindowsAndMessaging::{GetAncestor, WindowFromPoint, GA_ROOT},
};

/// Neighbouring points may differ this much in one colour and still be the same plain surface, such as a soft shade.
const SOFT: u8 = 3;
/// TickLet is nowhere near as large.
const MOST: i32 = 1000;

/// Memory for one small picture. It is empty again when it goes, whatever has happened.
struct Glimpse {
    dc: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
    bits: *mut u32,
    w: i32,
    h: i32,
}

impl Glimpse {
    fn new(w: i32, h: i32) -> Option<Glimpse> {
        if !(1..=MOST).contains(&w) || !(1..=MOST).contains(&h) {
            return None;
        }
        let header = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        };
        let info = BITMAPINFO { bmiHeader: header, ..Default::default() };
        unsafe {
            let dc = CreateCompatibleDC(None);
            let mut bits = std::ptr::null_mut::<c_void>();
            let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
                let _ = DeleteDC(dc);
                return None;
            };
            let before = SelectObject(dc, bitmap.into());
            let g = Glimpse { dc, bitmap, before, bits: bits.cast(), w, h };
            // Without this promise of Windows there is no picture.
            let kept_in = VirtualLock(bits, g.bytes()).is_ok() && WerRegisterExcludedMemoryBlock(bits, g.bytes() as u32).is_ok();
            kept_in.then_some(g)
        }
    }

    fn len(&self) -> usize {
        (self.w * self.h) as usize
    }

    fn bytes(&self) -> usize {
        self.len() * size_of::<u32>()
    }

    fn is_plain(&self) -> bool {
        let all = unsafe { std::slice::from_raw_parts(self.bits, self.len()) };
        let w = self.w as usize;
        let rows = all.windows(2).enumerate().all(|(i, p)| (i + 1) % w == 0 || alike(p[0], p[1]));
        rows && all.iter().zip(all.iter().skip(w)).all(|(a, b)| alike(*a, *b))
    }

    fn wipe(&self) {
        for i in 0..self.len() {
            unsafe { self.bits.add(i).write_volatile(0) };
        }
    }
}

impl Drop for Glimpse {
    fn drop(&mut self) {
        unsafe {
            let _ = GdiFlush();
            self.wipe();
            let _ = WerUnregisterExcludedMemoryBlock(self.bits.cast());
            let _ = VirtualUnlock(self.bits.cast(), self.bytes());
            SelectObject(self.dc, self.before);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

fn alike(a: u32, b: u32) -> bool {
    a.to_le_bytes().iter().zip(b.to_le_bytes()).take(3).all(|(a, b)| a.abs_diff(b) <= SOFT)
}

/// Whether nothing is drawn at a place of the screen where this window can be seen.
pub fn is_plain(window: HWND, place: Rect) -> bool {
    let (right, bottom) = (place.x + place.w - 1, place.y + place.h - 1);
    for (x, y) in [(place.x, place.y), (right, bottom), ((place.x + right) / 2, (place.y + bottom) / 2)] {
        let top = unsafe { WindowFromPoint(POINT { x, y }) };
        if top.is_invalid() {
            return false;
        }
        if owner(top) == Some(std::process::id()) {
            // TickLet itself is there already.
            return true;
        }
        if unsafe { GetAncestor(top, GA_ROOT) } != window {
            return false;
        }
    }
    let Some(g) = Glimpse::new(place.w, place.h) else { return false };
    unsafe {
        let screen = GetDC(None);
        let drawn = BitBlt(g.dc, 0, 0, g.w, g.h, Some(screen), place.x, place.y, SRCCOPY);
        ReleaseDC(None, screen);
        let _ = GdiFlush();
        drawn.is_ok() && g.is_plain()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn painted(g: &Glimpse, colour: impl Fn(i32, i32) -> u32) {
        for i in 0..g.w * g.h {
            unsafe { g.bits.add(i as usize).write(colour(i % g.w, i / g.w)) };
        }
    }

    #[test]
    fn a_plain_place_has_nothing_drawn_on_it() {
        let g = Glimpse::new(100, 30).unwrap();
        painted(&g, |x, y| 0x20_2020 + 0x01_0101 * ((x + y) / 20) as u32);
        assert!(g.is_plain(), "a soft shade is plain");
        painted(&g, |x, y| if (x, y) == (99, 29) { 0xFF_FFFF } else { 0 });
        assert!(!g.is_plain());
        painted(&g, |x, _| if x < 50 { 0x30_3030 } else { 0x50_5050 });
        assert!(!g.is_plain(), "a tab of another colour begins there");
    }

    #[test]
    fn the_memory_is_empty_afterwards() {
        let g = Glimpse::new(100, 30).unwrap();
        painted(&g, |_, _| 0xABCDEF);
        g.wipe();
        assert!((0..g.len()).all(|i| unsafe { g.bits.add(i).read() } == 0));
    }

    #[test]
    fn impossible_sizes_are_refused() {
        for (w, h) in [(0, 5), (5, 0), (-1, 5), (i32::MAX, 5), (5, i32::MAX), (1920, 40)] {
            assert!(Glimpse::new(w, h).is_none());
        }
        assert!(!is_plain(HWND::default(), Rect::new(-30_000, -30_000, 10, 10)));
    }

    /// Nothing in this file can write to the disk or into the log.
    #[test]
    fn no_file_and_no_log_are_near() {
        let code = include_str!("glimpse.rs").split("#[cfg(test)]").next().unwrap();
        for word in ["std::fs", "File", "diag", "println", "Clipboard"] {
            assert!(!code.contains(word), "{word}");
        }
    }
}
