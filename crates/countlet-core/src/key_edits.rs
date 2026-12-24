//! Changed shortcuts that cannot be saved yet, because another action or another app has the same one.

use crate::{hotkey::Hotkey, settings::Command};
use std::collections::{BTreeMap, BTreeSet};

/// The shortcut of each action, or nothing for one without.
pub type Keys = BTreeMap<Command, Option<Hotkey>>;

/// Why a shortcut needs the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    /// Both actions show the same shortcut.
    Same(Command),
    /// Windows has given it to another app.
    Taken,
    /// It belongs to this action, whose own new shortcut cannot be saved.
    Waits(Command),
}

#[derive(Debug, Default)]
pub struct KeyEdits {
    drafts: Keys,
    taken: BTreeSet<Command>,
}

impl KeyEdits {
    pub fn is_empty(&self) -> bool {
        self.drafts.is_empty()
    }

    pub fn discard(&mut self) {
        *self = KeyEdits::default();
    }

    /// The user has chosen this one. Every change is a new chance for those that were taken.
    pub fn set(&mut self, saved: &Keys, c: Command, key: Option<Hotkey>) {
        self.taken.clear();
        if of(saved, c) == key {
            self.drafts.remove(&c);
        } else {
            self.drafts.insert(c, key);
        }
    }

    /// What the page shows for this action.
    pub fn key(&self, saved: &Keys, c: Command) -> Option<Hotkey> {
        self.drafts.get(&c).copied().unwrap_or_else(|| of(saved, c))
    }

    /// The changes that can be saved together, so that no two actions end up with the same shortcut.
    pub fn ready(&self, saved: &Keys) -> Keys {
        let mut all = self.drafts.clone();
        all.retain(|c, key| !self.taken.contains(c) && (key.is_none() || self.same(saved, *c).is_none()));
        // One that has to wait keeps its old shortcut, which others may be waiting for in turn.
        while let Some(c) = all.keys().copied().find(|c| self.blocked(saved, *c, &all).is_some()) {
            all.remove(&c);
        }
        all
    }

    /// These are saved now.
    pub fn done(&mut self, saved: &Keys) {
        self.drafts.retain(|c, _| !saved.contains_key(c));
    }

    /// Another app has the shortcut of this one.
    pub fn refuse(&mut self, c: Command) {
        self.taken.insert(c);
    }

    pub fn trouble(&self, saved: &Keys, c: Command) -> Option<Trouble> {
        if let Some(other) = self.same(saved, c) {
            return Some(Trouble::Same(other));
        }
        self.drafts.get(&c)?;
        if self.taken.contains(&c) {
            return Some(Trouble::Taken);
        }
        self.blocked(saved, c, &self.ready(saved)).map(Trouble::Waits)
    }

    /// What to tell the user about it, or nothing if all is well.
    pub fn warning(&self, saved: &Keys, c: Command) -> Option<String> {
        let text = match self.trouble(saved, c)? {
            Trouble::Same(other) => format!("Same as {}", other.name()),
            Trouble::Taken => "In use by another app".into(),
            Trouble::Waits(other) => return Some(format!("Not saved until {} is", other.name())),
        };
        Some(if self.drafts.contains_key(&c) { text + ". Not saved" } else { text })
    }

    /// Another action that shows the same shortcut.
    fn same(&self, saved: &Keys, c: Command) -> Option<Command> {
        let key = self.key(saved, c)?;
        Command::ALL.into_iter().find(|o| *o != c && self.key(saved, *o) == Some(key))
    }

    /// Who still has the new shortcut of `c` once `all` are saved.
    fn blocked(&self, saved: &Keys, c: Command, all: &Keys) -> Option<Command> {
        let key = self.key(saved, c)?;
        Command::ALL.into_iter().find(|o| *o != c && !all.contains_key(o) && of(saved, *o) == Some(key))
    }
}

fn of(keys: &Keys, c: Command) -> Option<Hotkey> {
    keys.get(&c).copied().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use Command::{Follow, Restart, StartPause, Stop};

    fn key(k: u8) -> Option<Hotkey> {
        Some(Hotkey::ctrl_alt(k.into()))
    }

    /// Start / Pause has A, Stop has B, and Restart has none.
    fn saved() -> Keys {
        Keys::from([(StartPause, key(b'A')), (Stop, key(b'B')), (Restart, None)])
    }

    fn after(changes: &[(Command, Option<Hotkey>)]) -> KeyEdits {
        let mut e = KeyEdits::default();
        changes.iter().for_each(|(c, k)| e.set(&saved(), *c, *k));
        e
    }

    fn warnings(e: &KeyEdits) -> Vec<(Command, String)> {
        Command::ALL.into_iter().filter_map(|c| Some((c, e.warning(&saved(), c)?))).collect()
    }

    #[test]
    fn a_free_shortcut_is_saved_at_once() {
        for k in [key(b'X'), None] {
            let e = after(&[(Stop, k)]);
            assert_eq!((e.ready(&saved()), warnings(&e)), (Keys::from([(Stop, k)]), vec![]));
        }
    }

    #[test]
    fn the_same_one_twice_is_shown_but_not_saved() {
        let e = after(&[(StartPause, key(b'B'))]);
        assert_eq!(e.key(&saved(), StartPause), key(b'B'));
        assert!(e.ready(&saved()).is_empty() && !e.is_empty());
        assert_eq!(warnings(&e), [(StartPause, "Same as Stop. Not saved".into()), (Stop, "Same as Start / Pause".into())]);
    }

    #[test]
    fn changing_either_of_them_ends_it() {
        // Two actions can exchange their shortcuts this way.
        let e = after(&[(StartPause, key(b'B')), (Stop, key(b'A'))]);
        assert_eq!((e.ready(&saved()).len(), warnings(&e)), (2, vec![]));
        let e = after(&[(StartPause, key(b'B')), (Stop, None)]);
        assert_eq!((e.ready(&saved()).len(), warnings(&e)), (2, vec![]));
        let e = after(&[(StartPause, key(b'B')), (StartPause, key(b'A'))]);
        assert!(e.is_empty() && warnings(&e).is_empty(), "back to what is saved");
    }

    #[test]
    fn a_clash_does_not_hold_up_the_others() {
        let e = after(&[(StartPause, key(b'B')), (Follow, key(b'F'))]);
        assert_eq!(e.ready(&saved()), Keys::from([(Follow, key(b'F'))]));
        // Neither is saved yet.
        let e = after(&[(Restart, key(b'X')), (Follow, key(b'X'))]);
        assert!(e.ready(&saved()).is_empty());
        assert_eq!(warnings(&e), [(Restart, "Same as Follow active window. Not saved".into()), (Follow, "Same as Restart. Not saved".into())]);
    }

    #[test]
    fn one_that_another_app_has_keeps_its_old_shortcut() {
        let mut e = after(&[(StartPause, key(b'B')), (Stop, key(b'X'))]);
        e.refuse(Stop);
        assert!(e.ready(&saved()).is_empty(), "Stop keeps B, so Start / Pause cannot have it");
        assert_eq!(warnings(&e), [(StartPause, "Not saved until Stop is".into()), (Stop, "In use by another app. Not saved".into())]);
        e.set(&saved(), Follow, key(b'F'));
        assert_eq!(e.ready(&saved()).len(), 3, "each change tries again");
    }

    #[test]
    fn what_is_saved_or_discarded_is_no_longer_waiting() {
        let mut e = after(&[(StartPause, key(b'B')), (Follow, key(b'F'))]);
        e.done(&e.ready(&saved()));
        assert_eq!(e.drafts.keys().copied().collect::<Vec<_>>(), [StartPause]);
        e.discard();
        assert!(e.is_empty() && e.key(&saved(), StartPause) == key(b'A'));
    }

    /// Whatever is changed, in any order, nothing that is saved clashes, and what is not saved says why.
    #[test]
    fn no_two_actions_ever_get_the_same_one() {
        let mut n = 1_u32;
        let mut next = |most: usize| {
            n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (n >> 16) as usize % most
        };
        let (mut saved, mut e) = (saved(), KeyEdits::default());
        for _ in 0..20_000 {
            let k = next(6);
            e.set(&saved, Command::ALL[next(5)], if k == 0 { None } else { key(b'A' + k as u8) });
            if next(4) == 0 {
                e.refuse(Command::ALL[next(5)]);
            }
            let ready = e.ready(&saved);
            saved.extend(&ready);
            e.done(&ready);
            let mut all: Vec<_> = saved.values().flatten().map(|k| k.key).collect();
            all.sort_unstable();
            assert!(all.windows(2).all(|w| w[0] != w[1]), "{saved:?}");
            assert!(e.drafts.keys().all(|c| e.warning(&saved, *c).is_some()), "{e:?} {saved:?}");
        }
    }
}
