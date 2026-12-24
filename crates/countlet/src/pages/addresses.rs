//! Parts of websites whose time is counted by itself. Nothing else of any address ever reaches CountLet.

use super::{
    picking::address,
    questions::{Question, Questions},
    strings, Page,
};
use crate::{
    parts::{saved::Saved, views::Views},
    signal::Me,
    tracking::Tracking,
    usage::{Ask, Report},
    Live,
};
use countlet_core::{browser::host, settings::UsageSettings};
use slint::SharedString;
use std::rc::Rc;

pub struct AddressesPage {
    me: Me<AddressesPage>,
    saved: Rc<Saved>,
    tracking: Rc<Tracking>,
    questions: Rc<Questions>,
    views: Rc<Views>,
}

/// The address to count, or why it cannot be.
fn wanted(u: &UsageSettings, text: &str) -> Result<String, &'static str> {
    let found = address(text).filter(|a| a.contains('/'));
    let found = found.ok_or("Enter a website with a part after it, such as youtube.com/shorts")?;
    match () {
        () if u.is_excepted_site(&found) => Err("You excluded this website, so CountLet doesn't record it"),
        () if u.addresses.contains(&found) => Err("This address is already in the list"),
        () if u.addresses.len() >= UsageSettings::MOST_ADDRESSES => Err("You have reached the maximum number of addresses"),
        () => Ok(found),
    }
}

impl AddressesPage {
    pub fn new(
        saved: Rc<Saved>,
        tracking: Rc<Tracking>,
        questions: Rc<Questions>,
        views: Rc<Views>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|me| AddressesPage { me: Me::new(me), saved, tracking, questions, views })
    }

    fn add(&self, text: &str) -> SharedString {
        let found = wanted(&self.saved.settings().borrow().usage, text);
        match found {
            Ok(a) => {
                self.tracking.change(|u| {
                    u.addresses.insert(a);
                });
                SharedString::new()
            }
            Err(why) => why.into(),
        }
    }

    fn remove(&self, i: i32) {
        let at = |i: usize| self.saved.settings().borrow().usage.addresses.iter().nth(i).cloned();
        let Some(a) = usize::try_from(i).ok().and_then(at) else { return };
        self.tracking.change(|u| {
            u.addresses.remove(&a);
        });
        self.tracking.ask(Ask::HasAddress(a));
    }

    /// Time was saved for one that was just removed. It may have been added again meanwhile.
    fn offer_to_forget(&self, a: &str) {
        let gone = !self.saved.settings().borrow().usage.addresses.contains(a);
        if gone && self.views.settings_in_view().is_some() {
            let detail = format!("CountLet no longer counts {a} by itself. You can also delete the saved address. Its time stays, as time on {}.", host(a));
            let q = Question::new("Delete the saved address?", &detail, "Delete").or("Keep");
            let a = a.to_owned();
            self.questions.ask(q, self.me.call(move |p| p.tracking.ask(Ask::ForgetAddress(a.clone()))));
        }
    }
}

impl Page for AddressesPage {
    fn connect(&self, l: &Live<'_>) {
        let me = self.me.weak();
        l.on_track_address(move |text| me.upgrade().map_or(SharedString::new(), |p| p.add(&text)));
        l.on_untrack_address(self.me.link(AddressesPage::remove));
    }

    fn fill(&self, views: &Views) {
        let all = self.saved.settings().borrow().usage.addresses.clone();
        let text = match all.len() {
            0 => "Count parts of a website by themselves, such as youtube.com/shorts".into(),
            1..=2 => all.iter().cloned().collect::<Vec<_>>().join(", "),
            n => format!("{n} addresses"),
        };
        views.each(|l| {
            l.set_addresses(strings(all.iter().cloned()));
            l.set_addresses_text(text.as_str().into());
        });
    }

    fn news(&self, r: &Report) {
        if let Report::HasAddress(a, true) = r {
            self.offer_to_forget(a);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn which_addresses_can_be_counted() {
        let mut u = UsageSettings::default();
        assert_eq!(wanted(&u, " https://www.YouTube.com/Shorts/?x=1 "), Ok("youtube.com/shorts".into()));
        assert!(wanted(&u, "youtube.com").is_err(), "a whole website is counted anyway");
        assert!(wanted(&u, "youtube.com/watch?v=1").is_ok_and(|a| a == "youtube.com/watch"));
        assert!(wanted(&u, "").is_err());
        u.addresses.insert("youtube.com/shorts".into());
        assert!(wanted(&u, "youtube.com/shorts").is_err());
        u.hidden_sites.add("bank.org");
        assert!(wanted(&u, "bank.org/cards").is_err());
        u.addresses = (0..UsageSettings::MOST_ADDRESSES).map(|i| format!("a.org/{i}")).collect();
        assert!(wanted(&u, "b.org/x").is_err());
    }
}
