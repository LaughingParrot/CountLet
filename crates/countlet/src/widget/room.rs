//! Finds room for the widget in a bar.

use super::stage::Stage;
use countlet_core::gaps::{fit, height_in, slide, Bar, Need, Spot};

/// Heights of the widget.
const FLOATING: f32 = 44.0;
const IN_TITLE_BAR: f32 = 27.0;
const IN_TASKBAR: f32 = 32.0;
/// Kept free beside the widget.
const MARGIN: f32 = 8.0;
/// As much is enough where there is little room.
const TIGHT: f32 = 2.0;

/// Keeps the current spot as long as it is free, so the widget does not jump around.
/// Leaves it only when something else is there or it can be a pill again, and then goes no further than it must.
fn choose(free: &[(i32, i32)], need: Need, now: Option<Spot>, wanted: Option<i32>) -> Option<Spot> {
    let Some(now) = now else { return fit(free, need, wanted) };
    let best = if wanted.is_some() { fit(free, need, wanted) } else { slide(free, need, now.right) }?;
    let stays = fit(free, Need { margin: need.tight, ..need }, Some(now.right)) == Some(now);
    let could_grow = now.disc && !best.disc;
    Some(if stays && !could_grow { now } else { best })
}

/// The height that the widget would like to have there.
pub fn wish(stage: &Stage, taskbar: bool, loose: bool) -> f32 {
    match (loose, taskbar) {
        (true, _) => FLOATING * stage.floating_size(),
        (_, true) => IN_TASKBAR,
        _ => IN_TITLE_BAR,
    }
}

/// The spot, and how large the widget is there compared with the floating one. Its `disc` says that a pill
/// has no room; the user's own disc is no such case, so another choice acts at once.
pub fn find(stage: &Stage, bar: &Bar, wish: f32, now: Option<Spot>, wanted: Option<i32>) -> Option<(Spot, f32)> {
    let body = &stage.body;
    let size = height_in(bar.height as f32 / body.scale(), wish) / FLOATING;
    let need = Need {
        pill: body.px(body.pill_width() * size),
        disc: body.px(FLOATING * size),
        margin: body.px(MARGIN),
        tight: body.px(TIGHT),
        only_disc: stage.wants_disc(),
    };
    let now = now.map(|s| Spot { disc: s.disc || need.only_disc, ..s });
    let spot = choose(&bar.free, need, now, wanted)?;
    Some((Spot { disc: spot.disc && !need.only_disc, ..spot }, size))
}

/// The size of the pill in a usual title bar, with the room beside it.
pub fn in_title_bar(stage: &Stage) -> (i32, i32) {
    let body = &stage.body;
    let size = IN_TITLE_BAR / FLOATING;
    let width = if stage.wants_disc() { IN_TITLE_BAR } else { body.pill_width() * size };
    (body.px(width) + 2 * body.px(MARGIN), body.px(IN_TITLE_BAR))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEED: Need = Need { pill: 100, disc: 34, margin: 10, tight: 2, only_disc: false };

    fn at(right: i32, disc: bool) -> Option<Spot> {
        Some(Spot { right, disc })
    }

    #[test]
    fn a_spot_is_kept_while_it_is_free() {
        let free = [(0, 300), (400, 900)];
        assert_eq!(choose(&free, NEED, None, None), at(890, false));
        assert_eq!(choose(&free, NEED, at(200, false), None), at(200, false), "more room elsewhere is no reason to move");
        assert_eq!(choose(&free, NEED, at(350, false), None), at(290, false), "something is there now, and this is the nearest free place");
        assert_eq!(choose(&[(0, 202)], NEED, at(200, false), None), at(200, false), "the free part ends just beside it");
        assert_eq!(choose(&free, NEED, at(350, false), Some(250)), at(250, false));
        assert_eq!(choose(&[], NEED, at(200, false), None), None);
    }

    #[test]
    fn a_disc_becomes_a_pill_again_when_there_is_room() {
        assert_eq!(choose(&[(0, 60)], NEED, at(200, false), None), at(50, true));
        assert_eq!(choose(&[(0, 60)], NEED, at(50, true), None), at(50, true));
        assert_eq!(choose(&[(0, 60), (100, 400)], NEED, at(50, true), None), at(210, false));
        // The user's own disc stays where it is.
        let disc = Need { only_disc: true, ..NEED };
        assert_eq!(choose(&[(0, 60), (100, 400)], disc, at(50, true), None), at(50, true));
    }
}
