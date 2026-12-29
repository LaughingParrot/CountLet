//! Finds room for the widget in a bar.

use super::stage::Stage;
use countlet_core::gaps::{fit, height_in, slide, Bar, Need, Spot};

/// The height of the widget.
const FLOATING: f32 = 44.0;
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

/// How large it is in this bar: as large as it floats, unless the bar is too low for that.
fn size_in(stage: &Stage, bar: &Bar) -> f32 {
    height_in(bar.height as f32 / stage.body.scale(), FLOATING * stage.floating_size()) / FLOATING
}

/// The right end that it needs in this bar, so that its middle stays where it is now.
pub fn same_middle(stage: &Stage, bar: &Bar) -> i32 {
    let body = &stage.body;
    let size = size_in(stage, bar);
    let r = body.shape();
    r.x + (r.w + body.size_at(size, stage.wants_disc(), true).0) / 2
}

/// The spot, and how large the widget is there compared with the floating one. Its `disc` says that a pill
/// has no room; the user's own disc is no such case, so another choice acts at once.
pub fn find(stage: &Stage, bar: &Bar, now: Option<Spot>, wanted: Option<i32>) -> Option<(Spot, f32)> {
    let body = &stage.body;
    let size = size_in(stage, bar);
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

/// The size that it has in a title bar that is high enough, with the room beside it.
pub fn in_title_bar(stage: &Stage) -> (i32, i32) {
    let body = &stage.body;
    let size = stage.floating_size();
    let width = if stage.wants_disc() { FLOATING } else { body.pill_width() };
    (body.px(width * size) + 2 * body.px(MARGIN), body.px(FLOATING * size))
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
