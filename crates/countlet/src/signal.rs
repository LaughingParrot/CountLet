//! How the parts of Countlet reach each other without knowing each other.

use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

type Listener<A> = Rc<dyn Fn(A)>;

/// Something that others may want to know. The part that has it does not know who listens.
pub struct Signal<A = ()>(RefCell<Option<Listener<A>>>);

impl<A> Default for Signal<A> {
    fn default() -> Self {
        Signal(RefCell::new(None))
    }
}

impl<A> Signal<A> {
    /// There is one listener. A new one takes the place of the old one.
    pub fn connect(&self, f: impl Fn(A) + 'static) {
        self.0.replace(Some(Rc::new(f)));
    }

    pub fn send(&self, a: A) {
        // The listener may connect another one, so nothing is borrowed while it runs.
        let f = self.0.borrow().clone();
        if let Some(f) = f {
            f(a);
        }
    }
}

/// A part's own address, from which it makes callbacks. They do nothing once the part is gone.
pub struct Me<T>(Weak<T>);

impl<T: 'static> Me<T> {
    pub fn new(me: &Weak<T>) -> Self {
        Me(me.clone())
    }

    pub fn link<A: 'static>(&self, f: impl Fn(&T, A) + 'static) -> impl Fn(A) + 'static {
        let me = self.0.clone();
        move |a| {
            if let Some(me) = me.upgrade() {
                f(&me, a);
            }
        }
    }

    /// The same for one that is told nothing.
    pub fn call(&self, f: impl Fn(&T) + 'static) -> impl Fn() + 'static {
        let f = self.link(move |t, ()| f(t));
        move || f(())
    }

    pub fn weak(&self) -> Weak<T> {
        self.0.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct Part {
        me: Me<Part>,
        sum: Cell<i32>,
    }

    #[test]
    fn a_callback_ends_with_its_part() {
        let part = Rc::new_cyclic(|me| Part { me: Me::new(me), sum: Cell::new(0) });
        let signal = Signal::default();
        signal.send(1);
        signal.connect(part.me.link(|p, n| p.sum.set(p.sum.get() + n)));
        signal.send(2);
        assert_eq!(part.sum.get(), 2);
        let gone = part.me.weak();
        drop(part);
        assert!(gone.upgrade().is_none(), "a signal keeps nobody alive");
        signal.send(3);
    }

    #[test]
    fn a_listener_may_be_replaced_while_it_is_told() {
        let signal = Rc::new(Signal::default());
        let (inner, count) = (Rc::downgrade(&signal), Rc::new(Cell::new(0)));
        let n = count.clone();
        signal.connect(move |()| {
            let n = n.clone();
            if let Some(s) = inner.upgrade() {
                s.connect(move |()| n.set(n.get() + 1));
            }
        });
        signal.send(());
        signal.send(());
        assert_eq!(count.get(), 1);
    }
}
