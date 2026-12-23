//! The question at the top of a page. Whoever asks brings the texts and what happens after a yes.

use super::{Page, Place};
use crate::{parts::views::Views, signal::Me, Live};
use slint::SharedString;
use std::{cell::RefCell, rc::Rc};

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

type Yes = Box<dyn FnOnce()>;

pub struct Questions {
    me: Me<Questions>,
    views: Rc<Views>,
    open: RefCell<Option<(Question, Yes)>>,
}

impl Questions {
    pub fn new(views: Rc<Views>) -> Rc<Self> {
        Rc::new_cyclic(|me| Questions { me: Me::new(me), views, open: RefCell::new(None) })
    }

    /// `yes` runs after the main answer. A new question takes the place of one that is open.
    pub fn ask(&self, q: Question, yes: impl FnOnce() + 'static) {
        self.open.replace(Some((q, Box::new(yes))));
        self.views.fill();
    }

    /// 0 is the way back, 1 the main answer and 2 the other one.
    fn answer(&self, answer: i32) {
        // The answer may lead to the next question.
        let Some((_, yes)) = self.open.take() else { return };
        if answer == 1 {
            yes();
        }
        self.views.fill();
    }
}

impl Page for Questions {
    fn connect(&self, l: &Live<'_>) {
        l.on_answer_usage(self.me.link(Questions::answer));
    }

    fn fill(&self, views: &Views) {
        let q = self.open.borrow().as_ref().map(|(q, _)| q.clone()).unwrap_or_default();
        views.each(|l| {
            l.set_usage_detail(q.detail.clone());
            l.set_usage_first(q.main.clone());
            l.set_usage_second(q.other.clone());
            l.set_usage_back(q.back.clone());
            l.set_usage_title(q.title.clone());
        });
    }

    fn leave(&self, _: Place) {
        self.open.take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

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
}
