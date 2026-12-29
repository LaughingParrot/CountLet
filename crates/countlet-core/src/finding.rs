//! How CountLet may look for free space in a title bar, from the most private way on, and what it tries next.

use serde::{Deserialize, Serialize};

/// One way to find free space, the most private one first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Level {
    /// The window says for single points whether they are content or an empty bar.
    Ask,
    /// The app tells where its buttons and texts are, but not what they say.
    Positions,
    /// CountLet looks at the few places where TickLet could sit.
    Picture,
    /// The user has put it there.
    Hand,
}

/// What the user allows for all apps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Finding {
    #[default]
    WithPositions,
    AskOnly,
    ByHand,
    WithPicture,
}

/// What to do when TickLet does not fit where it sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    Use(Level),
    /// The user has never been asked whether CountLet may look at a picture.
    AskForPicture,
}

/// Asking a browser for positions switches on its help for screen readers, which makes it slower.
fn is_browser(class: &str) -> bool {
    class.starts_with("Chrome_WidgetWin") || class.starts_with("Mozilla")
}

pub fn may_ask_for_positions(class: &str) -> bool {
    !is_browser(class)
}

/// These say that everything in their title bar is empty, although it is not, or that nothing is. So their positions are
/// used even if CountLet shall only ask.
pub fn answers_wrongly(class: &str) -> bool {
    ["OpusApp", "XLMAIN", "PPTFrameClass", "ApplicationFrameWindow"].contains(&class)
}

/// What to try for a window, in this order. `own` was chosen for this app. A browser takes no part in positions, so it
/// is treated as if nothing was chosen.
pub fn ways(finding: Finding, own: Option<Level>, class: &str) -> Vec<Level> {
    if let Some(l) = own.filter(|l| *l != Level::Positions || !is_browser(class)) {
        return vec![if l == Level::Ask && answers_wrongly(class) { Level::Positions } else { l }];
    }
    let picture = match finding {
        Finding::ByHand => return vec![Level::Hand],
        Finding::AskOnly => return vec![if answers_wrongly(class) { Level::Positions } else { Level::Ask }],
        Finding::WithPositions => false,
        Finding::WithPicture => true,
    };
    let all = [(Level::Ask, !answers_wrongly(class)), (Level::Positions, !is_browser(class)), (Level::Picture, picture)];
    all.into_iter().filter(|(_, yes)| *yes).map(|(l, _)| l).collect()
}

/// The user says that TickLet does not fit where `now` has put it: one step further, whatever is chosen for all apps,
/// because this is about one app only. After the last step it begins again. `pictures` is the user's answer, if there
/// is one.
pub fn after_no(now: Level, class: &str, finding: Finding, pictures: Option<bool>) -> Next {
    match now {
        Level::Hand if answers_wrongly(class) => Next::Use(Level::Positions),
        Level::Hand => Next::Use(Level::Ask),
        Level::Ask if !is_browser(class) => Next::Use(Level::Positions),
        Level::Ask | Level::Positions if finding == Finding::WithPicture => Next::Use(Level::Picture),
        Level::Ask | Level::Positions => match pictures {
            Some(true) => Next::Use(Level::Picture),
            Some(false) => Next::Use(Level::Hand),
            None => Next::AskForPicture,
        },
        Level::Picture => Next::Use(Level::Hand),
    }
}

/// Whether all of it is so far left that another way may find a better place.
pub fn is_far_left(free: &[(i32, i32)], width: i32) -> bool {
    free.iter().all(|(_, b)| *b < width / 2)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Level::*;

    const APP: &str = "SomeWindow";
    const BROWSER: &str = "Chrome_WidgetWin_1";

    #[test]
    fn the_most_private_way_comes_first() {
        let of = |f, class| ways(f, None, class);
        assert_eq!(of(Finding::default(), APP), [Ask, Positions]);
        assert_eq!(of(Finding::WithPicture, APP), [Ask, Positions, Picture]);
        assert_eq!((of(Finding::AskOnly, APP), of(Finding::ByHand, APP)), (vec![Ask], vec![Hand]));
        for class in ["OpusApp", "XLMAIN", "PPTFrameClass", "ApplicationFrameWindow"] {
            assert_eq!(of(Finding::default(), class), [Positions]);
            assert_eq!(of(Finding::AskOnly, class), [Positions], "asking would never work there");
            assert_eq!(ways(Finding::default(), Some(Ask), class), [Positions]);
        }
    }

    #[test]
    fn a_browser_is_never_asked_for_positions() {
        for class in [BROWSER, "MozillaWindowClass"] {
            assert_eq!(ways(Finding::default(), Some(Positions), class), [Ask], "chosen for many apps at once");
            assert!(!may_ask_for_positions(class));
            for f in [Finding::WithPositions, Finding::AskOnly, Finding::ByHand, Finding::WithPicture] {
                assert!(!ways(f, None, class).contains(&Positions) && !ways(f, Some(Positions), class).contains(&Positions));
                assert_ne!(after_no(Ask, class, f, None), Next::Use(Positions));
            }
        }
    }

    #[test]
    fn every_no_goes_one_step_further() {
        let no = |now, class, pictures| after_no(now, class, Finding::WithPositions, pictures);
        assert_eq!(no(Ask, APP, None), Next::Use(Positions));
        assert_eq!((no(Positions, APP, None), no(Ask, BROWSER, None)), (Next::AskForPicture, Next::AskForPicture));
        assert_eq!((no(Positions, APP, Some(true)), no(Positions, APP, Some(false))), (Next::Use(Picture), Next::Use(Hand)));
        assert_eq!(no(Picture, APP, Some(true)), Next::Use(Hand));
        assert_eq!((no(Hand, APP, None), no(Hand, "OpusApp", None)), (Next::Use(Ask), Next::Use(Positions)), "it begins again");
        for f in [Finding::AskOnly, Finding::ByHand] {
            assert_eq!(after_no(Ask, APP, f, None), Next::Use(Positions), "the user has said no for this app");
            assert_eq!(after_no(Positions, APP, f, None), Next::AskForPicture);
        }
        assert_eq!(after_no(Ask, BROWSER, Finding::WithPicture, None), Next::Use(Picture));
    }

    #[test]
    fn a_place_far_left_is_no_good_answer() {
        assert!(is_far_left(&[(10, 200)], 1920) && is_far_left(&[], 10));
        assert!(!is_far_left(&[(10, 200), (900, 1700)], 1920));
    }
}
