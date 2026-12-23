use super::*;

const H: i64 = 3_600_000;
const M: i64 = 60_000;

/// 23:30 to 7:00, on a day that begins at 0.
fn plan() -> Night {
    Night::new(0, 24 * H, &Schedule { bed: 1410, wake: 420 })
}

#[test]
fn where_a_night_lies() {
    let n = plan();
    assert_eq!((n.bed, n.wake), (23 * H + 30 * M, 31 * H));
    let late = Night::new(0, 24 * H, &Schedule { bed: 60, wake: 540 });
    assert_eq!((late.bed, late.wake), (25 * H, 33 * H), "one o'clock belongs to the evening before");
    let early = Night::new(0, 24 * H, &Schedule { bed: 1200, wake: 1430 });
    assert_eq!((early.bed, early.wake), (20 * H, 23 * H + 50 * M));
}

#[test]
fn lengths() {
    assert_eq!(Schedule { bed: 1410, wake: 420 }.length(), 450);
    assert_eq!(Schedule { bed: 60, wake: 540 }.length(), 480);
}

#[test]
fn the_longest_gap_is_sleep() {
    let n = plan();
    let used = [(20 * H, 22 * H), (22 * H + 10 * M, 24 * H + 12 * M), (31 * H + 24 * M, 40 * H)];
    let e = n.estimate(&used, 50 * H);
    assert_eq!(e.sleep, Some((24 * H + 12 * M, 31 * H + 24 * M)));
    assert_eq!(e.used, [(23 * H + 30 * M, 24 * H + 12 * M)]);
}

#[test]
fn a_moment_at_night_does_not_split_it() {
    let n = plan();
    let used = [(20 * H, 23 * H), (27 * H, 27 * H + M), (31 * H, 32 * H)];
    assert_eq!(n.estimate(&used, 50 * H).sleep, Some((23 * H, 31 * H)));
    let used = [(20 * H, 23 * H), (26 * H, 26 * H + 20 * M), (31 * H, 32 * H)];
    assert_eq!(n.estimate(&used, 50 * H).sleep, Some((26 * H + 20 * M, 31 * H)));
}

#[test]
fn without_use_on_both_sides_nothing_is_claimed() {
    let n = plan();
    assert_eq!(n.estimate(&[], 50 * H).sleep, None);
    assert_eq!(n.estimate(&[(10 * H, 18 * H), (31 * H, 32 * H)], 50 * H).sleep, None);
    assert_eq!(n.estimate(&[(20 * H, 23 * H), (36 * H, 37 * H)], 50 * H).sleep, None);
    // A few hours in the middle of use are not a night.
    assert_eq!(n.estimate(&[(20 * H, 28 * H), (30 * H, 40 * H)], 50 * H).sleep, None);
}

#[test]
fn a_night_that_is_not_over() {
    let n = plan();
    assert!(!n.is_over(30 * H) && n.is_over(31 * H));
}

#[test]
fn averages() {
    let days = [Some((23 * H, 31 * H)), None, Some((24 * H, 31 * H))];
    let nights: Vec<_> = days
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let day = i as i64 * 24 * H;
            let n = Night::new(day, day + 24 * H, &Schedule { bed: 1410, wake: 420 });
            let used = if i == 0 { vec![(n.bed, n.bed + 30 * M)] } else { vec![(n.bed, n.bed + 2 * M)] };
            let sleep = s.map(|(a, b): (i64, i64)| (a + day, b + day));
            NightReport { night: n, sleep, used, corrected: false }
        })
        .collect();
    let s = Summary::new(&nights);
    assert_eq!((s.average, s.difference, s.late), (Some(7 * H + 30 * M), Some(H), 1));
    assert_eq!(Summary::new(&nights[..1]).difference, None, "one night has no difference");
}

#[test]
fn a_correction_lands_in_the_right_night() {
    let n = plan();
    assert_eq!(n.at(1410, 420), Some((23 * H + 30 * M, 31 * H)));
    assert_eq!(n.at(75, 420), Some((25 * H + 15 * M, 31 * H)));
    assert_eq!(n.at(420, 420), None);
}
