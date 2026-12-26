//! Which message can be seen now. One at a time, and none leaves before it could be read.

use std::{collections::VecDeque, time::Duration};

/// Nothing is there between two messages.
pub const GAP: Duration = Duration::from_secs(1);
/// After the mouse has left it.
const LINGERS: Duration = Duration::from_millis(1200);

/// How long a message stays: until another one waits, and if none does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stay {
    pub least: Duration,
    pub most: Duration,
}

impl Stay {
    pub fn just(time: Duration) -> Self {
        Stay { least: time, most: time }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item<K, T> {
    /// A newer message about the same takes the place of this one.
    pub about: K,
    /// It cannot wait behind the others.
    pub urgent: bool,
    pub stay: Stay,
    /// It is out of date then, wherever it is.
    pub until: Option<Duration>,
    pub what: T,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Step<T> {
    Nothing,
    /// It begins now.
    Show(T),
    /// It has left without an answer.
    Leave(T),
}

#[derive(Debug)]
pub struct Queue<K, T> {
    now: Option<(Item<K, T>, Duration)>,
    /// When the mouse was on it last.
    held: Option<Duration>,
    waiting: VecDeque<Item<K, T>>,
    free: Duration,
}

impl<K, T> Default for Queue<K, T> {
    fn default() -> Self {
        Queue { now: None, held: None, waiting: VecDeque::new(), free: Duration::ZERO }
    }
}

impl<K: PartialEq, T: Clone> Queue<K, T> {
    pub fn is_empty(&self) -> bool {
        self.now.is_none() && self.waiting.is_empty()
    }

    pub fn now(&self) -> Option<&T> {
        self.now.as_ref().map(|(i, _)| &i.what)
    }

    /// Those that can be seen or wait for it.
    pub fn all(&self) -> impl Iterator<Item = &T> {
        self.now().into_iter().chain(self.waiting.iter().map(|i| &i.what))
    }

    pub fn add(&mut self, item: Item<K, T>) {
        if self.now.as_ref().is_some_and(|(i, _)| i.about == item.about) {
            self.now = None;
            return self.waiting.push_front(item);
        }
        let old = self.waiting.iter().position(|i| i.about == item.about);
        match old {
            Some(i) => self.waiting[i] = item,
            None if item.urgent => {
                let behind = self.waiting.iter().take_while(|i| i.urgent).count();
                self.waiting.insert(behind, item);
            }
            None => self.waiting.push_back(item),
        }
    }

    /// What happens now. `held` is whether the mouse is on the message, or something else is in its place.
    pub fn step(&mut self, now: Duration, held: bool) -> Step<T> {
        self.waiting.retain(|i| i.until.is_none_or(|end| end > now));
        // A countdown goes on whether it is seen or not, so it waits for nobody.
        let hurries = self.waiting.iter().position(|i| i.until.is_some());
        if let Some(i) = hurries.filter(|i| *i > 0) {
            let first = self.waiting.remove(i);
            first.into_iter().for_each(|i| self.waiting.push_front(i));
        }
        let Some((item, since)) = &self.now else {
            if held || now < self.free && hurries.is_none() {
                return Step::Nothing;
            }
            let Some(next) = self.waiting.pop_front() else { return Step::Nothing };
            let what = next.what.clone();
            (self.now, self.held) = (Some((next, now)), None);
            return Step::Show(what);
        };
        if held {
            self.held = Some(now);
        }
        let stays = if self.waiting.is_empty() { item.stay.most } else { item.stay.least };
        let end = item.until.unwrap_or_else(|| {
            let looked = self.held.map_or(Duration::ZERO, |h| h.saturating_add(LINGERS));
            since.saturating_add(stays).max(looked)
        });
        if now < end && (hurries.is_none() || item.until.is_some()) {
            return Step::Nothing;
        }
        let what = item.what.clone();
        self.end(now);
        Step::Leave(what)
    }

    fn end(&mut self, now: Duration) {
        self.now = None;
        if !self.waiting.is_empty() {
            self.free = now + GAP;
        }
    }

    /// Takes out those that were answered or are out of date.
    pub fn remove(&mut self, now: Duration, gone: impl Fn(&T) -> bool) {
        self.waiting.retain(|i| !gone(&i.what));
        if self.now().is_some_and(&gone) {
            self.end(now);
        }
    }

    /// The user wants other times now, which count at once.
    pub fn restay(&mut self, stay: impl Fn(&T) -> Option<Stay>) {
        for i in self.now.iter_mut().map(|(i, _)| i).chain(self.waiting.iter_mut()) {
            i.stay = stay(&i.what).unwrap_or(i.stay);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: fn(u64) -> Duration = Duration::from_secs;

    fn item(name: &'static str) -> Item<&'static str, &'static str> {
        Item { about: name, urgent: false, stay: Stay { least: S(5), most: S(20) }, until: None, what: name }
    }

    #[test]
    fn alone_it_stays_long_and_with_others_it_goes_early() {
        let mut q = Queue::default();
        q.add(item("a"));
        assert_eq!(q.step(S(0), false), Step::Show("a"));
        assert_eq!(q.step(S(19), false), Step::Nothing);
        assert_eq!(q.step(S(20), false), Step::Leave("a"));
        assert!(q.is_empty());
        q.add(item("b"));
        assert_eq!(q.step(S(20), false), Step::Show("b"), "nobody waited, so there is no gap");
        q.add(item("c"));
        assert_eq!(q.step(S(24), false), Step::Nothing, "each one gets at least its shortest time");
        assert_eq!(q.step(S(25), false), Step::Leave("b"));
        assert_eq!(q.step(S(25), false), Step::Nothing, "there is a gap");
        assert_eq!(q.step(S(26), false), Step::Show("c"));
        // Its shortest time is over already.
        q.add(item("d"));
        q.add(item("e"));
        assert_eq!(q.step(S(33), false), Step::Leave("c"));
    }

    #[test]
    fn the_mouse_holds_it() {
        let mut q = Queue::default();
        q.add(item("a"));
        q.step(S(0), false);
        q.add(item("b"));
        for t in 0..100 {
            assert_eq!(q.step(S(t), true), Step::Nothing);
        }
        assert_eq!(q.step(S(100), false), Step::Nothing, "a moment after it");
        assert_eq!(q.step(S(101), false), Step::Leave("a"));
        assert_eq!(q.step(S(200), true), Step::Nothing, "its place is taken");
    }

    #[test]
    fn the_same_thing_waits_once() {
        let mut q = Queue::default();
        q.add(item("a"));
        q.step(S(0), false);
        q.add(item("b"));
        q.add(item("c"));
        q.add(Item { what: "b2", ..item("b") });
        assert_eq!(q.all().collect::<Vec<_>>(), [&"a", &"b2", &"c"]);
        q.add(Item { what: "a2", ..item("a") });
        assert_eq!(q.step(S(1), false), Step::Show("a2"), "at once in the place of the old one");
        assert_eq!(q.all().count(), 3);
    }

    #[test]
    fn the_timer_goes_first() {
        let mut q = Queue::default();
        q.add(item("a"));
        q.step(S(0), false);
        q.add(item("b"));
        q.add(Item { urgent: true, ..item("timer") });
        q.add(Item { urgent: true, ..item("break") });
        assert_eq!(q.all().collect::<Vec<_>>(), [&"a", &"timer", &"break", &"b"]);
    }

    #[test]
    fn what_is_out_of_date_goes() {
        let mut q = Queue::default();
        q.add(item("a"));
        q.step(S(0), false);
        q.add(Item { until: Some(S(30)), ..item("c") });
        q.add(Item { until: Some(S(4)), ..item("b") });
        assert_eq!(q.step(S(1), true), Step::Leave("a"), "a countdown waits for nobody");
        assert_eq!(q.step(S(1), false), Step::Show("c"), "also not for the gap");
        assert_eq!(q.step(S(5), false), Step::Nothing);
        assert_eq!(q.all().count(), 1, "the other countdown is over");
        q.add(item("d"));
        assert_eq!(q.step(S(29), false), Step::Nothing, "a countdown is seen to its end");
        assert_eq!(q.step(S(30), true), Step::Leave("c"), "and no longer");
        q.remove(S(30), |t| *t == "d");
        assert!(q.is_empty());
    }

    #[test]
    fn other_times_count_at_once() {
        let mut q = Queue::default();
        q.add(item("a"));
        q.step(S(0), false);
        q.restay(|_| Some(Stay::just(S(3))));
        assert_eq!(q.step(S(3), false), Step::Leave("a"));
    }
}
