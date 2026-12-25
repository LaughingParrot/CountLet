//! The rows of some time, as they are read for a report.

use super::KnownApp;
use countlet_core::{browser::Shown, report::{Span, Stay}, settings::UsageSettings};
use std::collections::HashMap;

/// The rows of some time, in the order in which they happened.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Rows {
    pub apps: Vec<KnownApp>,
    pub sites: Vec<Shown>,
    pub spans: Vec<Span>,
    pub stays: Vec<Stay>,
}

impl Rows {
    /// Only what touches the time between the two.
    pub fn within(&self, from: i64, to: i64) -> Rows {
        let mut places = HashMap::new();
        let mut rows = Rows { apps: self.apps.clone(), sites: self.sites.clone(), ..Default::default() };
        for (i, s) in self.spans.iter().enumerate().filter(|(_, s)| s.start < to && s.stop > from) {
            places.insert(i, rows.spans.len());
            rows.spans.push(s.clone());
        }
        let stays = self.stays.iter().filter_map(|s| Some(Stay { span: *places.get(&s.span)?, ..s.clone() }));
        rows.stays = stays.collect();
        rows
    }

    /// Leaves out what the user has excepted, as if it had never been recorded.
    pub fn hide(&mut self, settings: &UsageSettings) {
        let hidden: Vec<bool> = self.apps.iter().map(|a| settings.is_excepted(&a.exe)).collect();
        for s in &mut self.spans {
            s.app = s.app.filter(|a| !hidden[*a]);
        }
        let spans = &self.spans;
        let hidden = |s: &Shown| matches!(s, Shown::Site(name) if settings.is_excepted_site(name));
        let hidden: Vec<bool> = self.sites.iter().map(hidden).collect();
        self.stays.retain(|s| spans[s.span].app.is_some() && !hidden[s.site]);
    }
}
