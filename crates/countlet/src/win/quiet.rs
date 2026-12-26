//! Whether the user must not be disturbed now.

use super::{bars, call, clock, games, program::{behind, Seen}, screens, window};
use countlet_core::settings::{HealthSettings, Quiet};
use windows::Win32::Foundation::HWND;

/// All reasons but a call. `exe` is the app in front, and `front` its window.
pub fn is_on_without_call(s: &HealthSettings, exe: Option<&str>, front: HWND) -> bool {
    match s.quiet(clock::utc()) {
        Quiet::Off => false,
        Quiet::Everywhere => true,
        Quiet::Places => {
            exe.is_some_and(|e| s.quiet_apps.matches(e))
                || s.quiet_in_full && is_full(front)
                || s.quiet_in_games && is_game(s, front)
        }
    }
}

/// Told from the same rules by whoever wants to say something.
pub fn is_on(s: &HealthSettings, exe: Option<&str>, front: HWND) -> bool {
    s.waits_for_calls() && call::is_on() || is_on_without_call(s, exe, front)
}

/// The same for the window in front, whichever it is.
pub fn is_on_now(s: &HealthSettings) -> bool {
    let front = window::front_window();
    let exe = match behind(front) {
        Seen::App(p) => Some(p.exe),
        _ => None,
    };
    is_on(s, exe.as_deref(), front)
}

fn is_full(front: HWND) -> bool {
    let middle = window::frame(front).map(|r| (r.x + r.w / 2, r.y + r.h / 2));
    middle.and_then(screens::screen_at).is_some_and(|s| bars::fills(s.all).is_some()) || games::is_presenting()
}

/// What the user says about an app always wins.
fn is_game(s: &HealthSettings, front: HWND) -> bool {
    pretend!(|d| d.in_game.get());
    match behind(front) {
        Seen::App(p) if !s.not_games.contains(&p.exe.to_lowercase()) => p.is_game(),
        _ => false,
    }
}
