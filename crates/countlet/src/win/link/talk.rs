//! What the main thread and the relays tell each other: the wishes from the extension's window, whether a website that
//! the user calls with can be heard, and how CountLet stands.

use super::{copied, send, CLASS, GONE, PAGE};
use countlet_core::{browser::{Message, LONGEST_MESSAGE}, extension::{Asked, Reply, Status}};
use windows::Win32::{Foundation::{LPARAM, WPARAM}, UI::WindowsAndMessaging::FindWindowExW};

/// A relay is there and wants to know how CountLet stands.
pub(super) const HELLO: usize = PAGE + 3;
/// What the extension's window asks, as JSON.
pub(super) const ASKED: usize = PAGE + 4;
/// To a relay.
pub(super) const STATUS: usize = PAGE + 5;
pub(super) const REPLY: usize = PAGE + 6;

/// What a relay tells the main thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Word {
    Hello,
    /// The browser has ended.
    Gone,
    /// Whether a website that the user calls with can be heard in that browser.
    Call(bool),
    Asked(Asked),
}

/// Reads what a relay has sent, with its window. Any program could send it, so nothing is trusted.
pub fn heard(w: WPARAM, l: LPARAM) -> Option<(isize, Word)> {
    let (kind, bytes) = copied(l, LONGEST_MESSAGE)?;
    let word = match kind {
        HELLO => Word::Hello,
        GONE => Word::Gone,
        PAGE => match Message::parse(bytes)? {
            Message::Call(on) => Word::Call(on),
            _ => return None,
        },
        ASKED => Word::Asked(Asked::parse(bytes)?),
        _ => return None,
    };
    Some((w.0 as isize, word))
}

/// Tells every browser how CountLet stands.
pub fn tell_status(s: &Status) {
    pretend!(|d| d.statuses.borrow_mut().push(s.clone()));
    let mut last = None;
    while let Ok(relay) = unsafe { FindWindowExW(None, last, CLASS, None) } {
        give_status(relay.0 as isize, s);
        last = Some(relay);
    }
}

pub fn give_status(relay: isize, s: &Status) {
    pretend!(|d| d.statuses.borrow_mut().push(s.clone()));
    send(relay, STATUS, &serde_json::to_vec(s).unwrap_or_default());
}

pub fn reply(relay: isize, r: &Reply) {
    pretend!(|d| d.replies.borrow_mut().push((relay, r.clone())));
    send(relay, REPLY, &serde_json::to_vec(r).unwrap_or_default());
}
