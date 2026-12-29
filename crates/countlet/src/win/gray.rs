//! Takes the colours from every screen, with the magnifier that is a part of Windows and without magnifying anything.
//! No setting of Windows is changed, and when CountLet ends in whatever way, Windows brings the colours back.

use std::cell::Cell;
use windows::{
    core::w,
    Win32::{
        System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD},
        UI::Magnification::{MagInitialize, MagSetFullscreenColorEffect, MagUninitialize, MAGCOLOREFFECT},
    },
};

thread_local!(static IS_ON: Cell<bool> = const { Cell::new(false) });

/// How bright each colour is to the eye.
const RED: f32 = 0.2126;
const GREEN: f32 = 0.7152;
const BLUE: f32 = 0.0722;

/// Each row says what one colour of a point adds to red, green, blue and opacity.
const GRAY: [f32; 25] = [
    RED, RED, RED, 0.0, 0.0, //
    GREEN, GREEN, GREEN, 0.0, 0.0, //
    BLUE, BLUE, BLUE, 0.0, 0.0, //
    0.0, 0.0, 0.0, 1.0, 0.0, //
    0.0, 0.0, 0.0, 0.0, 1.0,
];
const AS_IT_IS: [f32; 25] = {
    let mut all = [0.0; 25];
    let mut i = 0;
    while i < 5 {
        all[i * 6] = 1.0;
        i += 1;
    }
    all
};

/// The user has a colour filter of Windows on, which belongs to them.
fn has_filter() -> bool {
    let (mut on, mut size) = (0u32, 4u32);
    let key = w!("Software\\Microsoft\\ColorFiltering");
    let found = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key, w!("Active"), RRF_RT_REG_DWORD, None, Some((&raw mut on).cast()), Some(&mut size))
    };
    found.is_ok() && on != 0
}

/// Must be called on one thread only. False if Windows does not do it.
pub fn set(on: bool) -> bool {
    pretend!(|d| {
        d.gray.set(on);
        true
    });
    if IS_ON.get() == on {
        return true;
    }
    if on && has_filter() {
        return false;
    }
    let show = |colours| unsafe { MagSetFullscreenColorEffect(&MAGCOLOREFFECT { transform: colours }) }.as_bool();
    let done = if on {
        if !unsafe { MagInitialize() }.as_bool() {
            return false;
        }
        let applied = show(GRAY);
        if !applied {
            let _ = unsafe { MagUninitialize() };
        }
        applied
    } else {
        let done = show(AS_IT_IS);
        if done {
            let _ = unsafe { MagUninitialize() };
        }
        done
    };
    if done {
        IS_ON.set(on);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a point of this colour becomes.
    fn seen(m: &[f32; 25], [r, g, b]: [f32; 3]) -> [f32; 3] {
        [0, 1, 2].map(|to| r * m[to] + g * m[5 + to] + b * m[10 + to])
    }

    #[test]
    fn white_stays_white_and_colours_become_gray() {
        let near = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.001);
        assert!(near(seen(&GRAY, [1.0; 3]), [1.0; 3]));
        assert!(near(seen(&GRAY, [1.0, 0.0, 0.0]), [RED; 3]));
        assert!(near(seen(&AS_IT_IS, [0.2, 0.4, 0.6]), [0.2, 0.4, 0.6]));
        assert_eq!((GRAY[18], AS_IT_IS[18], AS_IT_IS[24]), (1.0, 1.0, 1.0));
    }
}
