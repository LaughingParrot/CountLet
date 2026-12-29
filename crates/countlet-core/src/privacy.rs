//! What the small i beside a setting says: what CountLet gets for it, what it never does, and what to expect. The window,
//! the tour and the privacy policy tell the same, and a test compares them.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Topic {
    AskAndPositions,
    AskOnly,
    ByHand,
    Picture,
    Taskbar,
    Tracking,
    Sites,
    PrivateWindows,
    Ai,
    Calls,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Badge {
    Recommended,
    MostPrivate,
    Experimental,
    /// Nothing of this happens until the user turns it on.
    OffAtFirst,
}

#[derive(Debug, Clone, Copy)]
pub struct Note {
    pub title: &'static str,
    pub badge: Option<Badge>,
    pub gets: &'static [&'static str],
    pub never: &'static [&'static str],
    pub good_to_know: &'static str,
}

impl Badge {
    pub fn name(self) -> &'static str {
        match self {
            Badge::Recommended => "Recommended",
            Badge::MostPrivate => "Most private",
            Badge::Experimental => "Experimental",
            Badge::OffAtFirst => "Off at first",
        }
    }
}

impl Topic {
    pub const ALL: [Topic; 10] = [
        Topic::AskAndPositions,
        Topic::AskOnly,
        Topic::ByHand,
        Topic::Picture,
        Topic::Taskbar,
        Topic::Tracking,
        Topic::Sites,
        Topic::PrivateWindows,
        Topic::Ai,
        Topic::Calls,
    ];

    pub fn note(self) -> Note {
        match self {
            Topic::AskAndPositions => Note {
                title: "Ask, then use positions",
                badge: Some(Badge::Recommended),
                gets: &["A number for each point of the title bar: content, button or empty", "In apps where that isn't enough, where their buttons and texts are"],
                never: &["Take a picture", "Read titles, addresses or text"],
                good_to_know: "Browsers are only asked, never for positions. In a few apps CountLet finds no place. There you can drag TickLet to one.",
            },
            Topic::AskOnly => Note {
                title: "Ask the window",
                badge: None,
                gets: &["A number for each point of the title bar: content, button or empty", "Only in Word, Excel, PowerPoint and Store apps: where their buttons and texts are"],
                never: &["Take a picture", "Read titles, addresses or text"],
                good_to_know: "Those apps answer wrongly when they are asked, so their positions are used. If you don't want that, choose By hand for them in the list of apps.",
            },
            Topic::ByHand => Note {
                title: "Place by hand",
                badge: Some(Badge::MostPrivate),
                gets: &["Where a window is and how wide it is"],
                never: &["Ask a window about its title bar", "Take a picture", "Read titles, addresses or text"],
                good_to_know: "Drag TickLet to a place once in each app. It comes back to it, but it can't notice when a tab or a button appears below it.",
            },
            Topic::Picture => Note {
                title: "Look at a picture too",
                badge: Some(Badge::Experimental),
                gets: &["Everything that asking gives", "If that finds nothing, a small picture of the places where TickLet could sit. It can show parts of tab titles or addresses"],
                never: &["Look at the rest of the window", "Read the text in the picture", "Save it or send it. It is erased at once"],
                good_to_know: "Use this only if TickLet finds no place in an app that you need. Windows and the graphics card keep their own copy of what is on the screen, with or without CountLet.",
            },
            Topic::Taskbar => Note {
                title: "Snap to taskbar",
                badge: None,
                gets: &["Where the buttons of the taskbar are"],
                never: &["Read what they are called", "Take a picture"],
                good_to_know: "Only while TickLet sits in the taskbar, or when you drag it there.",
            },
            Topic::Tracking => Note {
                title: "Usage tracking",
                badge: Some(Badge::OffAtFirst),
                gets: &["Which app is in front and for how long", "When apps open and close, and when the computer is locked or asleep"],
                never: &["Save window titles or file names", "Look at what you type or what is on the screen", "Send anything"],
                good_to_know: "The history is on this computer and isn't encrypted. Other programs under your Windows account could read it. You can delete it at any time.",
            },
            Topic::Sites => Note {
                title: "Websites",
                badge: Some(Badge::OffAtFirst),
                gets: &["The name of the website in front, such as video.example", "Whether it plays sound, so that a call there isn't disturbed"],
                never: &["Save full addresses or titles of pages", "Read what is on a page"],
                good_to_know: "This needs the browser extension. It talks only to CountLet on this computer. You can exclude websites, and name parts of one that count by themselves.",
            },
            Topic::PrivateWindows => Note {
                title: "Private windows",
                badge: Some(Badge::OffAtFirst),
                gets: &["That a private window is in use, and for how long"],
                never: &["Learn or save which website is open there"],
                good_to_know: "Each browser asks you separately whether the extension may run in private windows.",
            },
            Topic::Ai => Note {
                title: "AI access",
                badge: Some(Badge::OffAtFirst),
                gets: &["An AI app that you connect can read your usage, but not change it"],
                never: &["Contact an AI app by itself", "Share websites, private browsing time or your sleep without a switch of their own"],
                good_to_know: "Many AI apps work online, under their own privacy policy. What you have excluded is never shared.",
            },
            Topic::Calls => Note {
                title: "Calls",
                badge: None,
                gets: &["Whether an app uses the microphone or the camera", "Whether an app or website that you call with plays sound"],
                never: &["Open the microphone or the camera, listen or look", "Save whether or with whom you were in a call"],
                good_to_know: "During a call nothing covers your screen and nothing cuts the sound. If CountLet misses a call, turn on In a call in the quick panel.",
            },
        }
    }

    pub fn from_number(n: i32) -> Option<Topic> {
        usize::try_from(n).ok().and_then(|n| Topic::ALL.get(n).copied())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asking_tells_where_it_uses_positions_instead() {
        use crate::finding::{ways, Finding, Level};
        assert_eq!(ways(Finding::AskOnly, None, "OpusApp"), [Level::Positions]);
        let n = Topic::AskOnly.note();
        assert!(n.gets.iter().any(|g| g.contains("Word") && g.contains("buttons and texts")), "{:?}", n.gets);
        assert!(!n.never.contains(&"Ask where buttons and texts are"), "it does so there");
        assert!(!n.good_to_know.contains("doesn't work"));
    }

    #[test]
    fn every_note_says_everything_in_a_few_words() {
        for (i, t) in Topic::ALL.into_iter().enumerate() {
            assert_eq!((t as usize, Topic::from_number(i as i32)), (i, Some(t)));
            let n = t.note();
            assert!(!n.gets.is_empty() && !n.never.is_empty() && !n.good_to_know.is_empty());
            for line in n.gets.iter().chain(n.never) {
                assert!(line.len() <= 125 && !line.ends_with('.'), "{line}");
            }
            assert!(n.good_to_know.len() <= 190, "{}", n.title);
        }
        assert_eq!((Topic::from_number(-1), Topic::from_number(99)), (None, None));
    }

    /// The policy has a heading for each of them, so nobody can add one and forget the other.
    #[test]
    fn every_note_is_in_the_policy() {
        let policy = include_str!("../../../PRIVACY.md");
        for t in Topic::ALL {
            assert!(policy.contains(&format!("**{}", t.note().title)), "{} is missing in PRIVACY.md", t.note().title);
        }
    }
}
