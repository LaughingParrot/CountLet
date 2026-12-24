//! When the screen has no colours: by the plan of the night, or because the user wants it now.

/// The user's own choice counts until the plan changes next.
#[derive(Debug, Default)]
pub struct Gray {
    planned: bool,
    by_hand: Option<bool>,
}

impl Gray {
    /// Whether the screen is gray now. `plan` is what the settings say, or nothing if there is no plan.
    pub fn now(&mut self, plan: Option<bool>) -> bool {
        let planned = plan.unwrap_or(false);
        if std::mem::replace(&mut self.planned, planned) != planned {
            self.by_hand = None;
        }
        self.by_hand.unwrap_or(planned)
    }

    pub fn choose(&mut self, on: bool) {
        self.by_hand = (on != self.planned).then_some(on);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_plan_counts_until_the_user_says_something_else() {
        let mut g = Gray::default();
        assert!(!g.now(None) && !g.now(Some(false)) && g.now(Some(true)));
        g.choose(false);
        assert!(!g.now(Some(true)), "not tonight");
        assert!(!g.now(Some(false)) && g.now(Some(true)), "but the next night");
    }

    #[test]
    fn gray_by_hand_ends_with_the_next_change() {
        let mut g = Gray::default();
        g.choose(true);
        assert!(g.now(None) && g.now(Some(false)), "also without a plan");
        assert!(g.now(Some(true)));
        assert!(!g.now(Some(false)), "in the morning the colours are back");
        g.choose(true);
        g.choose(false);
        assert!(!g.now(None));
    }

    #[test]
    fn choosing_what_the_plan_says_is_no_exception_to_it() {
        let mut g = Gray::default();
        g.now(Some(true));
        g.choose(false);
        g.choose(true);
        assert!(g.now(Some(true)) && !g.now(None), "turned off in the settings");
    }
}
