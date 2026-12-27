use super::*;

const PILL: Place = Place { at: v(93.0, 57.0), size: v(122.0, 44.0), seated: false };
const DISC: Place = Place { at: v(54.0, 57.0), size: v(44.0, 44.0), seated: false };
const SEAT: Place = Place { at: v(190.0, 17.0), size: v(75.0, 27.0), seated: true };

fn until_still(g: &mut Garden) -> f32 {
    let mut t = 0.0;
    while !g.is_still() {
        assert!(t < 25.0, "it never comes to rest");
        g.pass(0.016);
        t += 0.016;
    }
    t
}

/// By hand along a line, in one second.
fn carry(g: &mut Garden, to: V) {
    let from = g.at();
    for i in 1..=60 {
        g.carry(from.towards(to, i as f32 / 60.0));
        g.pass(1.0 / 60.0);
    }
}

fn is_sound(g: &Garden) {
    for p in g.climbers().iter().flat_map(Climber::line) {
        assert!(p.x.is_finite() && p.y.is_finite() && p.len() < 3000.0, "{p:?}");
    }
}

#[test]
fn it_hangs_still_at_its_place_and_then_costs_nothing() {
    for place in [PILL, DISC, SEAT] {
        let mut g = Garden::new(place, true);
        until_still(&mut g);
        assert_eq!((g.at(), g.grasp(), g.depth()), (place.at, 1.0, 0.0));
        assert!(!g.flies());
        for c in g.climbers() {
            let end = *c.line().last().unwrap();
            assert!((end - place.at).len() < place.size.x, "it holds TickLet: {end:?}");
        }
    }
}

#[test]
fn within_the_status_area_the_plants_follow_and_there_is_no_water() {
    let mut g = Garden::new(PILL, true);
    carry(&mut g, v(400.0, 60.0));
    assert_eq!((g.grasp(), g.depth(), g.fallen().count()), (1.0, 0.0, 0));
    is_sound(&g);
    g.let_go();
    assert!(g.flies());
    until_still(&mut g);
    assert_eq!((g.at(), g.flies()), (PILL.at, false));
}

#[test]
fn below_it_they_tear_and_the_water_gets_bluer_with_the_depth() {
    let mut g = Garden::new(PILL, true);
    carry(&mut g, v(200.0, 98.0));
    assert_eq!(g.depth(), 0.0, "none before");
    carry(&mut g, v(260.0, 180.0));
    assert_eq!((g.grasp(), g.fallen().count()), (0.0, 2));
    let shallow = g.depth();
    carry(&mut g, v(260.0, 330.0));
    assert!(shallow > 0.05 && g.depth() > shallow + 0.2, "{shallow} {}", g.depth());
    assert!(!g.bubbles().is_empty());
    assert!(g.bubbles().iter().all(|b| b.at.y > SHORE), "they end at the status area");
    is_sound(&g);
}

#[test]
fn let_go_in_the_water_it_floats_up_and_is_caught_again() {
    for place in [PILL, DISC] {
        let mut g = Garden::new(place, true);
        carry(&mut g, v(300.0, 420.0));
        g.let_go();
        let mut lowest = g.at().y;
        g.pass(0.016);
        assert!(g.animals().iter().filter(|a| a.species == Species::Fish).count() == 3, "fish help it");
        while g.grasp() < 1.0 {
            g.pass(0.016);
            assert!(g.at().y < lowest + 12.0, "it rises");
            lowest = lowest.min(g.at().y);
        }
        let t = until_still(&mut g);
        assert!(t < 12.0, "{t}");
        assert_eq!((g.at(), g.depth(), g.bubbles().len(), g.fallen().count()), (place.at, 0.0, 0, 0));
        assert!(g.animals().is_empty());
    }
}

#[test]
fn into_the_title_bar_it_is_pulled_with_a_bounce() {
    let mut g = Garden::new(PILL, true);
    carry(&mut g, v(260.0, 40.0));
    g.set_place(SEAT, true);
    g.let_go();
    let mut past = false;
    g.pass(0.016);
    assert!(g.animals().iter().all(|a| a.species == Species::Bird) && g.animals().len() == 2);
    for _ in 0..90 {
        g.pass(0.016);
        past |= g.at().x < SEAT.at.x - 0.3;
    }
    assert!(past, "it swings a little too far");
    until_still(&mut g);
    assert_eq!(g.at(), SEAT.at);
}

fn birds(g: &Garden) -> usize {
    g.animals().iter().filter(|a| a.species == Species::Bird).count()
}

#[test]
fn birds_bring_it_home_from_far_away() {
    // From the other end of the status area, out of the title bar, and after the fish have brought it up far away.
    let mut far = Garden::new(PILL, true);
    carry(&mut far, v(420.0, 60.0));
    let mut out = Garden::new(SEAT, true);
    carry(&mut out, v(330.0, 60.0));
    out.set_place(PILL, true);
    let mut deep = Garden::new(PILL, true);
    carry(&mut deep, v(560.0, 150.0));
    for (name, mut g) in [("far", far), ("out", out), ("deep", deep)] {
        g.let_go();
        let mut most = 0;
        for _ in 0..180 {
            g.pass(0.016);
            most = most.max(birds(&g));
            assert!(g.at().y > 0.0, "{name}: it stays in sight");
        }
        assert_eq!(most, 2, "{name}");
        until_still(&mut g);
        assert_eq!((g.at(), birds(&g)), (PILL.at, 0), "{name}");
    }
}

#[test]
fn nearby_the_plants_need_no_help() {
    let mut g = Garden::new(PILL, true);
    carry(&mut g, v(130.0, 66.0));
    g.let_go();
    for _ in 0..120 {
        g.pass(0.016);
        assert_eq!(birds(&g), 0);
    }
}

#[test]
fn a_hidden_ticklet_leaves_the_plants_hanging() {
    let mut g = Garden::new(PILL, true);
    g.set_place(PILL, false);
    until_still(&mut g);
    assert_eq!(g.grasp(), 0.0);
    g.set_place(PILL, true);
    until_still(&mut g);
    assert_eq!(g.grasp(), 1.0);
}

#[test]
fn wild_movements_and_long_pauses_break_nothing() {
    let mut g = Garden::new(PILL, true);
    let mut c = Chance::new(3);
    for i in 0..600 {
        match i % 50 {
            49 => g.let_go(),
            _ => g.carry(v(c.between(0.0, 1800.0), c.between(0.0, 1000.0))),
        }
        g.pass(if i % 7 == 0 { 9.0 } else { 0.016 });
        assert!(g.at().len() < 3000.0 && g.fallen().count() < 60 && g.bubbles().len() < 40);
        is_sound(&g);
    }
    g.let_go();
    until_still(&mut g);
    assert_eq!(g.at(), PILL.at);
}

#[test]
fn autumn_comes_with_a_pause_and_goes_again() {
    let mut g = Garden::new(PILL, true);
    until_still(&mut g);
    assert_eq!((g.autumn(), g.litter().len()), (0.0, 0));
    g.set_paused(true);
    assert!(!g.is_still());
    let mut most = 0;
    for _ in 0..300 {
        g.pass(0.016);
        most = most.max(g.litter().len());
        assert!(g.litter().iter().all(|l| l.at.y < SHORE), "they stay in the status area");
    }
    assert!((3..=14).contains(&most), "{most}");
    until_still(&mut g);
    assert_eq!((g.autumn(), g.litter().len()), (1.0, 0));
    g.set_paused(true);
    assert!(g.is_still(), "nothing new");
    g.set_paused(false);
    until_still(&mut g);
    assert_eq!(g.autumn(), 0.0);
}
