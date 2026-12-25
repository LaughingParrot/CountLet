//! Finds free space in a title bar or the taskbar, and the widget's place in it.
//! Everything is in physical pixels, and measured from the left of the bar.

/// Neighbouring pixels may differ this much in one colour and still be the same plain surface, such as a soft shade.
const SOFT: u8 = 3;

/// The free parts of a bar, from left to right.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Bar {
    /// Width of the window or taskbar.
    pub width: i32,
    /// Top and height of the bar, from the top of its window.
    pub top: i32,
    pub height: i32,
    pub free: Vec<(i32, i32)>,
    pub dark: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Need {
    /// Width of the pill at its widest, with the action icon.
    pub pill: i32,
    pub disc: i32,
    /// Kept free on both sides.
    pub margin: i32,
    /// The user chose the disc.
    pub only_disc: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spot {
    /// Right edge.
    pub right: i32,
    pub disc: bool,
}

/// Parts of a picture where every column is plain. `pixels` holds rows of 0x00RRGGBB.
pub fn plain_parts(pixels: &[u32], width: usize) -> Vec<(i32, i32)> {
    if width == 0 || pixels.len() < width {
        return Vec::new();
    }
    let rows = pixels.len() / width;
    let at = |x: usize, y: usize| pixels[y * width + x];
    let plain = |x: usize| (1..rows).all(|y| alike(at(x, y), at(x, y - 1)));
    let mut found = Vec::new();
    let mut start = None;
    for x in 0..=width {
        let free = x < width && plain(x);
        let goes_on = free && (start.is_none() || alike(at(x, rows / 2), at(x - 1, rows / 2)));
        if !goes_on {
            if let Some(s) = start.take() {
                found.push((s as i32, x as i32));
            }
        }
        if free && start.is_none() {
            start = Some(x);
        }
    }
    found
}

pub(crate) fn alike(a: u32, b: u32) -> bool {
    a.to_le_bytes().iter().zip(b.to_le_bytes()).take(3).all(|(a, b)| a.abs_diff(b) <= SOFT)
}

/// Reads the title strip of a window. `pixels` starts at its top left corner, in rows of `width`.
/// `buttons` is the height of its window buttons, if Windows knows it.
/// Nothing if the strip cannot be understood, for example because it is all one colour.
pub fn title_bar(pixels: &[u32], width: usize, scale: f32, buttons: Option<i32>) -> Option<Bar> {
    /// The one Windows draws is 30 high, but only 23 of it are seen in a maximised window.
    const LEAST: f32 = 22.0;
    const USUAL: f32 = 36.0;
    /// Higher ones count only if their contents are in their middle. Else it is a title with a menu below.
    const HIGH: f32 = 48.0;
    /// Minimise, maximise and close.
    const BUTTONS: f32 = 140.0;
    let px = |v: f32| (v * scale).round() as usize;
    let rows = pixels.len().checked_div(width)?;
    let (least, edge) = (px(LEAST), px(3.0));
    if rows < least || least <= edge + 1 {
        return None;
    }
    let parts = plain_parts(&pixels[edge * width..(least - 1) * width], width);
    let all = width as i32;
    if parts.is_empty() || parts == [(0, all)] {
        return None;
    }
    // The bar ends where most of its gaps change, all taken together. A few columns are only a text or a picture that
    // begins lower.
    let wide = parts.iter().filter(|(a, b)| b - a >= px(24.0) as i32);
    let columns: Vec<_> = wide.flat_map(|&(a, b)| (a as usize..b as usize).step_by(4)).collect();
    if columns.is_empty() {
        return None;
    }
    let same = |y: &usize| {
        let changed = columns.iter().filter(|&x| !alike(pixels[y * width + x], pixels[(y - 1) * width + x])).count();
        2 * changed < columns.len()
    };
    let drawn = |y: usize| (y * width + 1..(y + 1) * width).any(|i| !alike(pixels[i], pixels[i - 1]));
    let height = match least + (least..rows).take_while(same).count() {
        // Its colour goes on below, so only the buttons can tell.
        end if end == rows || end > px(HIGH) && !drawn(end / 2) => match close_button(pixels, width, px) {
            Some(middle) => (2 * middle + 1).clamp(least, rows),
            None => (buttons.unwrap_or(0) as usize).max(px(USUAL)).min(rows),
        },
        end => end,
    };
    // What begins lower takes its place too. If then nothing is left, the upper part has to do.
    let whole = plain_parts(&pixels[edge * width..(height - 1) * width], width);
    let (parts, height) = if whole.iter().any(|(a, b)| b - a >= px(24.0) as i32) { (whole, height) } else { (parts, least) };
    let free = without(&parts, (all - px(BUTTONS) as i32, all));
    let dark = is_dark(&pixels[..least * width], width, &free);
    Some(Bar { width: all, top: 0, height: height as i32, free, dark })
}

/// The row in the middle of the cross that closes the window.
fn close_button(pixels: &[u32], width: usize, px: impl Fn(f32) -> usize) -> Option<usize> {
    let columns = width.checked_sub(px(34.0))?..width.checked_sub(px(12.0))?;
    let rows = pixels.len() / width;
    let drawn = |y: &usize| columns.clone().any(|x| !alike(pixels[y * width + x], pixels[y * width + x + 1]));
    let first = (px(3.0)..rows).find(drawn)?;
    let high = (first..rows).take_while(drawn).count();
    (px(6.0)..=px(16.0)).contains(&high).then_some(first + high / 2)
}

/// Height of the widget in a bar, not larger than `wish`. Everything is in the same unit.
pub fn height_in(bar: f32, wish: f32) -> f32 {
    const SMALLEST: f32 = 20.0;
    (bar - 2.0).clamp(SMALLEST, wish)
}

/// Whether light text is needed on these parts.
pub fn is_dark(pixels: &[u32], width: usize, parts: &[(i32, i32)]) -> bool {
    let rows = pixels.len().checked_div(width).unwrap_or(0);
    let middle = rows / 2 * width;
    let shown = parts.iter().flat_map(|(a, b)| (*a).max(0) as usize..(*b).max(0) as usize).step_by(8);
    let (mut sum, mut count) = (0u64, 0u64);
    for p in shown.filter_map(|x| pixels.get(middle + x)) {
        let [b, g, r, _] = p.to_le_bytes();
        sum += (u64::from(r) * 3 + u64::from(g) * 6 + u64::from(b)) / 10;
        count += 1;
    }
    count == 0 || sum / count < 128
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

/// The place closest to `wanted`, a right edge. Without a wish: far right, and rather a pill than a disc.
pub fn fit(free: &[(i32, i32)], need: Need, wanted: Option<i32>) -> Option<Spot> {
    let place = |&(a, b): &(i32, i32)| {
        let room = b.saturating_sub(a) - 2 * need.margin;
        let disc = need.only_disc || room < need.pill;
        let width = if disc { need.disc } else { need.pill };
        let (least, most) = (a + need.margin + width, b - need.margin);
        (room >= width).then(|| Spot { right: wanted.unwrap_or(most).clamp(least, most), disc })
    };
    let spots = free.iter().filter_map(place);
    match wanted {
        Some(w) => spots.min_by_key(|s| (s.right - w).abs()),
        None => spots.max_by_key(|s| (!s.disc, s.right)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEED: Need = Need { pill: 100, disc: 34, margin: 10, only_disc: false };

    fn spot(right: i32, disc: bool) -> Option<Spot> {
        Some(Spot { right, disc })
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
        assert_eq!(fit(&[(0, 119)], NEED, None), spot(109, true));
        assert_eq!(fit(&[(0, 54)], NEED, None), spot(44, true));
        assert_eq!(fit(&[(0, 53)], NEED, None), None);
        assert_eq!(fit(&[], NEED, Some(5)), None);
        assert_eq!(fit(&[(0, 500)], Need { only_disc: true, ..NEED }, None), spot(490, true));
    }

    #[test]
    fn free_space_between_buttons() {
        assert_eq!(free_between(100, &[(20, 30), (25, 50), (90, 200)]), [(0, 20), (50, 90)]);
        assert_eq!(free_between(100, &[(-5, 10), (40, 100)]), [(10, 40)]);
        assert_eq!(free_between(100, &[]), [(0, 100)]);
        assert_eq!(without(&[(0, 50), (60, 100)], (40, 70)), [(0, 40), (70, 100)]);
        assert_eq!(without(&[(0, 50)], (70, 70)), [(0, 50)]);
    }

    /// A bar 200 wide with a button, a box with a thin border and a soft shade.
    fn picture() -> Vec<u32> {
        let mut p = vec![0x20_2020; 200 * 30];
        for y in 0..30usize {
            for x in 0..200usize {
                let shade = (x / 40) as u32;
                p[y * 200 + x] += shade << 16 | shade << 8 | shade;
                let button = (50..60).contains(&x) && (10..20).contains(&y);
                let border = (100..150).contains(&x) && (y == 5 || y == 25);
                if button || border {
                    p[y * 200 + x] = 0x90_9090;
                }
            }
        }
        p
    }

    #[test]
    fn plain_parts_leave_out_everything_drawn() {
        let p = picture();
        let parts = plain_parts(&p, 200);
        assert_eq!(parts, [(0, 50), (60, 100), (150, 200)]);
        assert!(is_dark(&p, 200, &parts));
        let light: Vec<u32> = p.iter().map(|c| 0xFF_FFFF - c).collect();
        assert!(!is_dark(&light, 200, &parts));
    }

    #[test]
    fn a_tab_of_another_colour_ends_a_part() {
        let p: Vec<u32> = (0..100 * 10).map(|i| if i % 100 < 40 { 0x30_3030 } else { 0x50_5050 }).collect();
        assert_eq!(plain_parts(&p, 100), [(0, 40), (40, 100)]);
    }

    /// 400 x 60: a title at the left, buttons at the right, and a line where the bar ends.
    fn window(end: usize) -> Vec<u32> {
        let mut p = vec![0x20_2020; 400 * 60];
        for y in 0..60usize {
            for x in 0..400usize {
                let drawn = (10..20).contains(&y) && ((10..50).contains(&x) || (300..390).contains(&x));
                if drawn || y >= end {
                    p[y * 400 + x] = 0xF0_F0F0;
                }
            }
        }
        p
    }

    #[test]
    fn a_title_bar_ends_where_the_window_changes() {
        let bar = title_bar(&window(42), 400, 1.0, None).unwrap();
        assert_eq!((bar.width, bar.height, bar.dark), (400, 42, true));
        assert_eq!(bar.free, [(0, 10), (50, 260)]);
        assert_eq!(title_bar(&window(23), 400, 1.0, None).unwrap().height, 23, "maximised");
        assert_eq!([23.0, 30.0, 50.0, 5.0].map(|bar| height_in(bar, 27.0)), [21.0, 27.0, 27.0, 20.0]);
        assert_eq!(title_bar(&window(30), 400, 1.0, None).unwrap().height, 30, "one drawn by Windows");
        assert_eq!(title_bar(&window(60), 400, 1.0, None).unwrap().height, 36, "the usual height");
        assert_eq!(title_bar(&window(60), 400, 1.0, Some(44)).unwrap().height, 44);
        assert_eq!(title_bar(&window(60), 400, 1.0, Some(900)).unwrap().height, 60);
        // At 150 % the same buttons take more pixels.
        assert_eq!(title_bar(&window(60), 400, 1.5, None).unwrap().free, [(0, 10), (50, 190)]);
    }

    /// As in the Microsoft Store: the title begins below the rows that are looked at first.
    #[test]
    fn a_text_that_begins_lower_is_not_the_end_of_the_bar() {
        let mut p = window(48);
        let cross = |p: &mut Vec<u32>, middle: usize| {
            for i in 0..10 {
                (p[(middle - 5 + i) * 400 + 372 + i], p[(middle - 5 + i) * 400 + 381 - i]) = (0xF0_F0F0, 0xF0_F0F0);
            }
        };
        for y in 22..34 {
            for x in (70..130).step_by(3) {
                p[y * 400 + x] = 0xF0_F0F0;
            }
        }
        let bar = title_bar(&p, 400, 1.0, None).unwrap();
        assert_eq!((bar.height, height_in(bar.height as f32, 27.0)), (48, 27.0));
        assert_eq!(bar.free.last(), Some(&(128, 260)));
        assert!(!bar.free.iter().any(|(a, b)| *a < 70 && *b > 74), "the text is not free: {:?}", bar.free);
        // Between two tall letters there is a small gap that the low letters fill.
        let mut p = window(48);
        for y in 10..34 {
            for x in [150, 151, 180, 181].into_iter().chain((152..180).filter(|_| y >= 22)) {
                p[y * 400 + x] = 0xF0_F0F0;
            }
        }
        let bar = title_bar(&p, 400, 1.0, None).unwrap();
        assert_eq!((bar.height, bar.free), (48, vec![(0, 10), (50, 150), (182, 260)]));
        // A bar higher than usual, with a search box in its middle. The buttons stay at the top.
        let high = |box_from: usize| {
            let mut p: Vec<u32> = (0..400 * 64).map(|i| if i < 400 * 58 { 0x20_2020 } else { 0x30_3030 }).collect();
            cross(&mut p, 15);
            for y in box_from..box_from + 14 {
                p[y * 400 + 100..y * 400 + 200].fill(0x60_6060);
            }
            title_bar(&p, 400, 1.0, None).unwrap().height
        };
        assert_eq!(high(22), 58);
        assert_eq!(high(8), 31, "a title, and a menu below it in the same colour");
        // Without an end, the middle of the cross is the middle of the bar.
        let mut p = vec![0x20_2020; 400 * 60];
        cross(&mut p, 20);
        assert_eq!(title_bar(&p, 400, 1.0, None).unwrap().height, 41);
        let mut p = vec![0x20_2020; 400 * 60];
        cross(&mut p, 15);
        assert_eq!(title_bar(&p, 400, 1.0, Some(30)).unwrap().height, 31);
    }

    /// Protected windows, and windows that have not drawn yet, give one colour.
    #[test]
    fn a_strip_of_one_colour_is_not_a_title_bar() {
        assert_eq!(title_bar(&[0; 400 * 60], 400, 1.0, None), None);
        assert_eq!(title_bar(&window(20)[..400 * 20], 400, 1.0, None), None, "too low");
        assert_eq!(title_bar(&[], 0, 1.0, None), None);
        assert_eq!(title_bar(&[1, 2, 3], 1, 0.0, None), None);
    }

    #[test]
    fn odd_pictures_do_not_break_it() {
        assert!(plain_parts(&[], 0).is_empty());
        assert!(plain_parts(&[1, 2, 3], 10).is_empty());
        assert_eq!(plain_parts(&[7; 10], 10), [(0, 10)]);
        assert!(is_dark(&[], 0, &[(0, 10)]));
        assert!(is_dark(&[0; 10], 10, &[(-5, 900)]));
    }
}
