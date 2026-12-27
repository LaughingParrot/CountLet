//! The ring as the windows want it.

use crate::{RingDesign, RingInks};
use countlet_core::settings::{Colour, Design, Stages};
use slint::Color;

pub fn drawn([r, g, b]: Colour) -> Color {
    Color::from_rgb_u8(r, g, b)
}

pub fn design_of(d: Design) -> RingDesign {
    match d {
        Design::Standard => RingDesign::Standard,
        Design::Comet => RingDesign::Comet,
        Design::Ticks => RingDesign::Ticks,
        Design::Water => RingDesign::Water,
        Design::Orbit => RingDesign::Orbit,
        Design::Seconds => RingDesign::Seconds,
        Design::Aurora => RingDesign::Aurora,
        Design::Slice => RingDesign::Slice,
        Design::Ripple => RingDesign::Ripple,
        Design::Rainbow => RingDesign::Rainbow,
    }
}

pub fn inks_of(s: Stages) -> RingInks {
    let [a, b, c, d] = s.colours.map(drawn);
    let [until_a, until_b, until_c] = s.until.map(|p| f32::from(p) / 100.0);
    RingInks { staged: true, a, b, c, d, until_a, until_b, until_c }
}
