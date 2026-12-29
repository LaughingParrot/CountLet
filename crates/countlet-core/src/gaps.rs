//! Finds free space in a title bar or the taskbar, and the widget's place in it.
//! Everything is in physical pixels, and measured from the left of the bar.

/// The free parts of a bar, from left to right.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Bar {
    /// Width of the window or taskbar.
    pub width: i32,
    /// Top and height of the bar, from the top of its window.
    pub top: i32,
    pub height: i32,
    pub free: Vec<(i32, i32)>,
    /// Whether light text is needed on it, if CountLet knows.
    pub dark: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Need {
    /// Width of the pill at its widest, with the action icon.
    pub pill: i32,
    pub disc: i32,
    /// Kept free on both sides.
    pub margin: i32,
    /// As much is enough where there is little room.
    pub tight: i32,
    /// The user chose the disc.
    pub only_disc: bool,
    /// How small the pill and the disc may become where there is too little room, in percent.
    pub least: (i32, i32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spot {
    /// Right edge.
    pub right: i32,
    pub disc: bool,
    /// How large it is there, in percent of the size it has with enough room.
    pub percent: i32,
}

/// What a window says about one point of its title bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Free,
    Taken,
    /// It does not answer now, for example while it is still starting.
    Silent,
    /// Windows does not let CountLet ask, because the program has more rights.
    Blocked,
}

/// What asking a window has given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    Free(Vec<(i32, i32)>),
    Nothing,
    Silent,
    Blocked,
}

/// Asks for a point every `step`, from `end`, where the window buttons begin, to the left. That finds the best place
/// first, so `in_time` can end it: what was not asked counts as taken. Where free and taken meet, it asks for the exact
/// point, or a place just large enough would seem too small.
pub fn free_from_answers(end: i32, step: i32, mut ask: impl FnMut(i32) -> Answer, in_time: impl Fn() -> bool) -> Asked {
    let step = step.max(1);
    let mut free = Vec::new();
    let mut open: Option<(i32, i32)> = None;
    let mut x = end - 1;
    while x >= 0 && in_time() {
        match ask(x) {
            Answer::Free => {
                let right = match open {
                    Some(o) => o.1,
                    None if x == end - 1 => end,
                    None => last_free(x, x + step, |p| in_time() && ask(p) == Answer::Free) + 1,
                };
                open = Some((x, right));
            }
            Answer::Taken => {
                free.extend(open.take().map(|(a, b)| (last_free(a, x, |p| in_time() && ask(p) == Answer::Free), b)));
            }
            Answer::Blocked => return Asked::Blocked,
            Answer::Silent if free.is_empty() && open.is_none() => return Asked::Silent,
            Answer::Silent => break,
        }
        x -= step;
    }
    free.extend(open);
    // One free point alone says nothing about its neighbours.
    free.retain(|(a, b)| b - a > 1);
    free.reverse();
    if free.is_empty() { Asked::Nothing } else { Asked::Free(free) }
}

/// The last free point on the way from one that is free to one that is not. It changes only once in between.
fn last_free(mut yes: i32, mut no: i32, mut free: impl FnMut(i32) -> bool) -> i32 {
    while (no - yes).abs() > 1 {
        let p = yes + (no - yes) / 2;
        if free(p) {
            yes = p;
        } else {
            no = p;
        }
    }
    yes
}

/// The last row that is still free, going down from one that is.
pub fn last_free_row(from: i32, to: i32, free: impl FnMut(i32) -> bool) -> i32 {
    last_free(from, (to + 1).max(from), free)
}

/// The height of a title bar, so that TickLet is level with what is in it. `things` are the tops and bottoms of what lies
/// beside the window buttons, and `usual` is the height that Windows tells. Some apps have a higher bar than that.
pub fn height_beside(things: &[(i32, i32)], usual: i32, highest: i32) -> i32 {
    // What begins below is no part of the bar, and what is higher than any bar only holds others.
    let mut middles: Vec<_> = things.iter().filter(|(a, b)| b > a && *a >= 0 && *a < usual && *b <= highest).map(|(a, b)| a + b).collect();
    middles.sort_unstable();
    middles.get(middles.len() / 2).map_or(usual, |m| (*m).clamp(usual, highest.max(usual)))
}

/// What is free between the things in a title bar. Whatever is nearly as wide as the bar only holds others.
/// Nothing if there is not a single thing: then the window did not tell.
pub fn free_beside(end: i32, width: i32, things: &[(i32, i32)]) -> Option<Vec<(i32, i32)>> {
    let mut taken: Vec<_> = things.iter().copied().filter(|(a, b)| b > a && (b - a) * 10 < width * 6 && *b > 0 && *a < width).collect();
    if taken.is_empty() {
        return None;
    }
    taken.push((end, width));
    Some(free_between(width, &taken))
}

/// Keeps this much empty at the right end of the last free part, for something there that the app does not tell about.
pub fn spare_the_last(free: &mut Vec<(i32, i32)>, room: i32) {
    if let Some((from, to)) = free.pop().filter(|(a, b)| b - a > room) {
        free.push((from, to - room));
    }
}

/// Height of the widget in a bar, not larger than `wish`. Everything is in the same unit.
pub fn height_in(bar: f32, wish: f32) -> f32 {
    const SMALLEST: f32 = 20.0;
    (bar - 2.0).clamp(SMALLEST, wish)
}

/// What is left of `0..width` when `taken` is taken away.
pub fn free_between(width: i32, taken: &[(i32, i32)]) -> Vec<(i32, i32)> {
    let mut taken = taken.to_vec();
    taken.sort_unstable();
    let mut free = Vec::new();
    let mut from = 0;
    for (a, b) in taken {
        if a > from {
            free.push((from, a.min(width)));
        }
        from = from.max(b);
        if from >= width {
            return free;
        }
    }
    free.push((from, width));
    free
}

/// Takes `taken` out of `free`.
pub fn without(free: &[(i32, i32)], taken: (i32, i32)) -> Vec<(i32, i32)> {
    let cut = free.iter().flat_map(|&(a, b)| [(a, b.min(taken.0)), (a.max(taken.1), b)]);
    let mut left: Vec<_> = if taken.0 >= taken.1 { free.to_vec() } else { cut.filter(|(a, b)| a < b).collect() };
    left.dedup();
    left
}

/// How large something of this width can be in this room, in percent. In steps, so that it does not follow every pixel.
fn percent_in(room: i32, width: i32, least: i32) -> Option<i32> {
    const STEP: i32 = 5;
    if room >= width {
        return Some(100);
    }
    let percent = room.max(0) * 100 / width / STEP * STEP;
    (percent >= least).then_some(percent)
}

/// The place in one free part that is closest to `wanted`, or far right. In a narrow part it is a smaller pill, then a
/// disc, then a smaller disc.
fn place_in((a, b): (i32, i32), need: Need, wanted: Option<i32>) -> Option<Spot> {
    let room = b.saturating_sub(a);
    let inside = room - 2 * need.tight;
    let pill = percent_in(inside, need.pill, need.least.0).filter(|_| !need.only_disc);
    let (disc, percent) = match pill {
        Some(percent) => (false, percent),
        None => (true, percent_in(inside, need.disc, need.least.1)?),
    };
    let full = if disc { need.disc } else { need.pill };
    // Rounded up, so that it never touches what is beside it.
    let width = (full * percent + 99) / 100;
    let beside = ((room - width) / 2).min(need.margin);
    (beside >= need.tight).then(|| Spot { right: wanted.unwrap_or(i32::MAX).clamp(a + beside + width, b - beside), disc, percent })
}

/// The place closest to `wanted`, a right edge. Without a wish: rather a pill than a disc, rather large than small, and far right.
pub fn fit(free: &[(i32, i32)], need: Need, wanted: Option<i32>) -> Option<Spot> {
    let spots = free.iter().filter_map(|part| place_in(*part, need, wanted));
    match wanted {
        Some(w) => spots.min_by_key(|s| (s.right - w).abs()),
        None => spots.max_by_key(|s| (!s.disc, s.percent, s.right)),
    }
}

/// Something is at its place now: the nearest free one, and rather a pill than a disc.
pub fn slide(free: &[(i32, i32)], need: Need, from: i32) -> Option<Spot> {
    free.iter().filter_map(|part| place_in(*part, need, Some(from))).min_by_key(|s| (s.disc, (s.right - from).abs()))
}

/// What is left of the free parts when these parts are covered.
pub fn uncovered(free: &[(i32, i32)], covered: &[(i32, i32)]) -> Vec<(i32, i32)> {
    covered.iter().fold(free.to_vec(), |left, part| without(&left, *part))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEED: Need = Need { pill: 100, disc: 34, margin: 10, tight: 2, only_disc: false, least: (80, 60) };

    fn spot(right: i32, disc: bool) -> Option<Spot> {
        Some(Spot { right, disc, percent: 100 })
    }

    fn small(right: i32, disc: bool, percent: i32) -> Option<Spot> {
        Some(Spot { right, disc, percent })
    }

    #[test]
    fn ticklet_is_level_with_what_is_in_the_bar() {
        // Word, where Windows tells 37: a sign, two buttons, and what lies below the bar.
        let word = [(9, 37), (1, 61), (16, 46), (61, 135), (-28, 2), (-259, -259)];
        assert_eq!(height_beside(&word, 37, 80), 62);
        // The Microsoft Store, where Windows tells nothing: a sign, its name, the search box, a picture.
        assert_eq!(height_beside(&[(0, 0), (15, 45), (25, 36), (9, 51), (11, 48), (60, 138)], 27, 80), 60);
        assert_eq!(height_beside(&[(2, 30)], 37, 80), 37, "never lower than the window buttons");
        assert_eq!((height_beside(&[], 37, 80), height_beside(&[(0, 900)], 37, 80)), (37, 37));
    }

    #[test]
    fn without_a_wish_the_pill_goes_far_right() {
        assert_eq!(fit(&[(0, 500), (600, 760)], NEED, None), spot(750, false));
        assert_eq!(fit(&[(0, 500), (600, 660)], NEED, None), spot(490, false), "a pill beats a disc further right");
        assert_eq!(fit(&[(0, 60), (600, 660)], NEED, None), spot(650, true));
    }

    #[test]
    fn a_wish_is_followed_as_far_as_possible() {
        let free = [(0, 500), (600, 660)];
        assert_eq!(fit(&free, NEED, Some(300)), spot(300, false));
        assert_eq!(fit(&free, NEED, Some(-900)), spot(110, false));
        assert_eq!(fit(&free, NEED, Some(645)), spot(645, true), "in a narrow gap it becomes a disc");
        assert_eq!(fit(&free, NEED, Some(i32::MAX / 2)), spot(650, true));
    }

    #[test]
    fn exactly_enough_room_counts() {
        assert_eq!(fit(&[(0, 120)], NEED, None), spot(110, false));
        assert_eq!(fit(&[(0, 104)], NEED, None), spot(102, false), "a little less beside it is no reason to refuse");
        assert_eq!(fit(&[(0, 83)], NEED, None), spot(73, true));
        assert_eq!(fit(&[(0, 38)], NEED, None), spot(36, true));
        assert_eq!(fit(&[], NEED, Some(5)), None);
        assert_eq!(fit(&[(0, 500)], Need { only_disc: true, ..NEED }, None), spot(490, true));
    }

    #[test]
    fn with_too_little_room_it_gets_smaller_before_it_gives_up() {
        assert_eq!(fit(&[(0, 103)], NEED, None), small(99, false, 95), "a pill that is a little smaller");
        assert_eq!(fit(&[(0, 84)], NEED, None), small(82, false, 80));
        assert_eq!(fit(&[(0, 83)], NEED, None), spot(73, true), "then the disc");
        assert_eq!(fit(&[(0, 37)], NEED, None), small(35, true, 95), "then a smaller disc");
        assert_eq!(fit(&[(0, 25)], NEED, None), small(23, true, 60));
        assert_eq!(fit(&[(0, 24)], NEED, None), None, "too small to be read or clicked");
        assert_eq!(fit(&[(0, 104), (200, 290)], NEED, None), spot(102, false), "rather large than far right");
        // Whatever the room: it stays inside, with a little left on both sides.
        for room in 0..200 {
            for wanted in [None, Some(-50), Some(room / 2), Some(900)] {
                let Some(s) = fit(&[(1000, 1000 + room)], NEED, wanted.map(|w| w + 1000)) else { continue };
                let width = (if s.disc { NEED.disc } else { NEED.pill } * s.percent + 99) / 100;
                assert!(s.right - width >= 1002 && s.right <= 998 + room, "{room}: {s:?}");
            }
        }
    }

    #[test]
    fn free_space_between_buttons() {
        assert_eq!(free_between(100, &[(20, 30), (25, 50), (90, 200)]), [(0, 20), (50, 90)]);
        assert_eq!(free_between(100, &[(-5, 10), (40, 100)]), [(10, 40)]);
        assert_eq!(free_between(100, &[]), [(0, 100)]);
        assert_eq!(without(&[(0, 50), (60, 100)], (40, 70)), [(0, 40), (70, 100)]);
        assert_eq!(without(&[(0, 50)], (70, 70)), [(0, 50)]);
    }

    #[test]
    fn the_height_leaves_room_above_and_below() {
        assert_eq!([23.0, 30.0, 50.0, 5.0].map(|bar| height_in(bar, 27.0)), [21.0, 27.0, 27.0, 20.0]);
    }

    /// Content from 0 to 200 and from 500 to 600, buttons from 860 on.
    fn window(x: i32) -> Answer {
        if x < 200 || (500..600).contains(&x) { Answer::Taken } else { Answer::Free }
    }

    #[test]
    fn free_places_are_found_by_asking() {
        let Asked::Free(free) = free_from_answers(860, 12, window, || true) else { panic!() };
        assert_eq!(free, [(200, 500), (600, 860)], "to the pixel");
        assert_eq!(free_from_answers(860, 12, |_| Answer::Taken, || true), Asked::Nothing);
        assert_eq!(free_from_answers(0, 0, window, || true), Asked::Nothing);
    }

    /// Where TickLet can stay, it can also be put.
    #[test]
    fn a_small_gap_is_measured_exactly() {
        for gap in [1, 11, 31, 38, 47, 54] {
            let ask = |x| if x < 860 - gap { Answer::Taken } else { Answer::Free };
            let found = free_from_answers(860, 12, ask, || true);
            let right = if gap == 1 { Asked::Nothing } else { Asked::Free(vec![(860 - gap, 860)]) };
            assert_eq!(found, right, "{gap}");
        }
    }

    #[test]
    fn it_slides_to_the_nearest_place_and_shrinks_only_if_it_must() {
        let free = [(0, 500), (600, 660), (800, 1000)];
        assert_eq!(slide(&free, NEED, 640), spot(490, false));
        assert_eq!(slide(&free, NEED, 720), spot(910, false));
        assert_eq!(slide(&[(0, 50), (600, 660)], NEED, 500), spot(644, true));
        assert_eq!(slide(&[(0, 30)], NEED, 500), small(28, true, 75));
        assert_eq!(slide(&[(0, 20)], NEED, 500), None);
    }

    #[test]
    fn a_slow_window_gives_the_place_beside_the_buttons() {
        let asked = std::cell::Cell::new(0);
        let ask = |x| {
            asked.set(asked.get() + 1);
            window(x)
        };
        let Asked::Free(free) = free_from_answers(860, 12, ask, || asked.get() < 15) else { panic!() };
        assert_eq!(free, [(860 - 1 - 14 * 12, 860)]);
    }

    #[test]
    fn silence_is_not_the_same_as_no() {
        assert_eq!(free_from_answers(860, 12, |_| Answer::Silent, || true), Asked::Silent);
        assert_eq!(free_from_answers(860, 12, |_| Answer::Blocked, || true), Asked::Blocked);
        let stops = |x| if x < 700 { Answer::Silent } else { Answer::Free };
        assert!(matches!(free_from_answers(860, 12, stops, || true), Asked::Free(f) if f.len() == 1), "what it said before counts");
    }

    #[test]
    fn a_bar_ends_at_its_last_free_row() {
        for end in [21, 30, 47, 64] {
            assert_eq!(last_free_row(21, 64, |y| y <= end), end);
        }
        assert_eq!(last_free_row(21, 20, |_| true), 21);
    }

    #[test]
    fn free_places_beside_things() {
        let things = [(0, 1000), (10, 120), (300, 360), (860, 900), (5, 5), (-90, -10)];
        assert_eq!(free_beside(860, 1000, &things).unwrap(), [(0, 10), (120, 300), (360, 860)]);
        assert_eq!(free_beside(860, 1000, &[(0, 1000)]), None, "only something that holds others");
    }

    #[test]
    fn room_is_spared_for_what_the_app_does_not_tell() {
        let spared = |mut free: Vec<(i32, i32)>| {
            spare_the_last(&mut free, 60);
            free
        };
        assert_eq!(spared(vec![(0, 60), (740, 1128)]), [(0, 60), (740, 1068)]);
        assert_eq!(spared(vec![(0, 60), (1100, 1128)]), [(0, 60)], "all of it may be taken");
        assert_eq!(spared(Vec::new()), []);
    }

    #[test]
    fn covered_parts_are_not_free() {
        let free = [(0, 300), (400, 900)];
        assert_eq!(uncovered(&free, &[]), free);
        assert_eq!(uncovered(&free, &[(250, 500)]), [(0, 250), (500, 900)]);
        assert_eq!(uncovered(&free, &[(500, 600), (550, 700)]), [(0, 300), (400, 500), (700, 900)]);
        assert_eq!(uncovered(&free, &[(-50, 2000)]), []);
        assert_eq!(uncovered(&free, &[(700, 100)]), free, "nothing is covered by nothing");
    }
}
