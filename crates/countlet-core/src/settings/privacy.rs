//! What others may see of CountLet on this screen.

use super::Limit;
use serde::{Deserialize, Serialize};

const APP: &str = "this app";
const SITE: &str = "this website";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrivacySettings {
    /// The windows of CountLet are missing in screenshots, recordings and shared screens.
    pub hide_in_captures: bool,
    /// Reminders do not say which app or website they are about.
    pub hide_names: bool,
}

impl PrivacySettings {
    /// What a reminder may call these.
    pub(super) fn cover(self, limits: &mut [Limit]) {
        if self.hide_names {
            limits.iter_mut().for_each(|l| l.title = if l.site { SITE } else { APP }.into());
        }
    }
}

/// The title of a limit as the first words of a sentence. Names keep their own writing.
pub fn at_start(title: &str) -> &str {
    match title {
        APP => "This app",
        SITE => "This website",
        name => name,
    }
}
