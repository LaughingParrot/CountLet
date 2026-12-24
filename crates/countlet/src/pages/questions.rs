//! The question over a window. Whoever asks brings the texts and what happens after a yes.

use super::{Page, Place};
use crate::{parts::views::Views, signal::Me, Live};
use slint::SharedString;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Question {
    title: SharedString,
    detail: SharedString,
    main: SharedString,
    /// The other answer, if doing nothing needs more than a way back.
    other: SharedString,
    back: SharedString,
}

impl Question {
    pub fn new(title: &str, detail: &str, main: &str) -> Self {
        let other = SharedString::new();
        Question { title: title.into(), detail: detail.into(), main: main.into(), other, back: "Cancel".into() }
    }

    /// With this other answer, and no way back.
    pub fn or(self, other: &str) -> Self {
        Question { other: other.into(), back: SharedString::new(), ..self }
    }

    pub fn with_back(self, back: &str) -> Self {
        Question { back: back.into(), ..self }
    }
}

type Then = Box<dyn FnOnce(bool)>;

pub struct Questions {
    me: Me<Questions>,
    views: Rc<Views>,
    open: RefCell<Option<(Question, Then)>>,
    /// Counts the questions, so that each has a number of its own.
    asked: Cell<u32>,
}

impl Questions {
    pub fn new(views: Rc<Views>) -> Rc<Self> {
        Rc::new_cyclic(|me| Questions { me: Me::new(me), views, open: RefCell::new(None), asked: Cell::new(0) })
    }

    /// `yes` runs after the main answer. A new question takes the place of one that is open.
    pub fn ask(&self, q: Question, yes: impl FnOnce() + 'static) {
        self.ask_either(q, |agreed| {
            if agreed {
                yes();
            }
        });
    }

    /// `then` learns whether it was the main answer. Gives the number of the question.
    pub fn ask_either(&self, q: Question, then: impl FnOnce(bool) + 'static) -> u32 {
        self.open.replace(Some((q, Box::new(then))));
        self.asked.set(self.asked.get().wrapping_add(1));
        self.views.fill();
        self.asked.get()
    }

    /// There is nothing to decide any more. Counts as the way back, unless another question is open by now.
    pub fn withdraw(&self, number: u32) {
        if number == self.asked.get() {
            self.answer(0);
        }
    }

    /// 0 is the way back, 1 the main answer and 2 the other one.
    fn answer(&self, answer: i32) {
        // The answer may lead to the next question.
        let Some((_, then)) = self.open.take() else { return };
        then(answer == 1);
        self.views.fill();
    }
}

impl Page for Questions {
    fn connect(&self, l: &Live<'_>) {
        l.on_answer_question(self.me.link(Questions::answer));
    }

    fn fill(&self, views: &Views) {
        let q = self.open.borrow().as_ref().map(|(q, _)| q.clone()).unwrap_or_default();
        views.each(|l| {
            l.set_question_detail(q.detail.clone());
            l.set_question_first(q.main.clone());
            l.set_question_second(q.other.clone());
            l.set_question_back(q.back.clone());
            l.set_question_title(q.title.clone());
        });
    }

    fn leave(&self, _: Place) {
        self.open.take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_main_answer_does_something_and_an_answer_may_ask_again() {
        let q = Questions::new(Rc::default());
        let done = Rc::new(Cell::new(0));
        for answer in [0, 2, 1] {
            let d = done.clone();
            q.ask(Question::new("A?", "", "Yes").or("Keep"), move || d.set(d.get() + 1));
            q.answer(answer);
            q.answer(1);
        }
        assert_eq!(done.get(), 1, "each question is answered once");
        let (again, d) = (q.clone(), done.clone());
        q.ask(Question::new("B?", "", "Yes"), move || again.ask(Question::new("C?", "", "Yes"), move || d.set(9)));
        q.answer(1);
        assert_eq!(q.open.borrow().as_ref().map(|(q, _)| q.title.to_string()), Some("C?".into()));
        q.answer(1);
        assert_eq!(done.get(), 9);
    }

    #[test]
    fn a_question_that_is_withdrawn_counts_as_no_and_never_takes_another_one_with_it() {
        let q = Questions::new(Rc::default());
        let heard = Rc::new(RefCell::new(Vec::new()));
        let ask = |name: &'static str| {
            let h = heard.clone();
            q.ask_either(Question::new(name, "", "Yes"), move |yes| h.borrow_mut().push((name, yes)))
        };
        let first = ask("A?");
        q.withdraw(first);
        q.withdraw(first);
        assert_eq!(*heard.borrow(), [("A?", false)]);
        ask("B?");
        q.withdraw(first);
        q.answer(1);
        assert_eq!(*heard.borrow(), [("A?", false), ("B?", true)]);
    }
}
