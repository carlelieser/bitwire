//! When a copied link is offered (FEATURES F-1.2): not twice within ten
//! minutes, and not when it is already a job. A link is remembered only for
//! those ten minutes.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::links::CopiedLink;

pub const REOFFER: Duration = Duration::from_secs(10 * 60);

/// The links offered lately, and when.
#[derive(Default)]
pub struct Ledger {
    offered_at: HashMap<String, Instant>,
}

impl Ledger {
    /// Forgets the links offered ten minutes or more before `now`.
    pub fn forget_expired(&mut self, now: Instant) {
        self.offered_at.retain(|_, at| now.duration_since(*at) < REOFFER);
    }

    pub fn clear(&mut self) {
        self.offered_at.clear();
    }

    /// The links worth offering at `now`, which are then counted as offered:
    /// those not remembered, and not a job's.
    pub fn fresh(
        &mut self,
        links: Vec<CopiedLink>,
        now: Instant,
        is_job: impl Fn(&str) -> bool,
    ) -> Vec<CopiedLink> {
        let fresh: Vec<CopiedLink> = links
            .into_iter()
            .filter(|link| !self.offered_at.contains_key(&link.url) && !is_job(&link.url))
            .collect();
        for link in &fresh {
            self.offered_at.insert(link.url.clone(), now);
        }
        fresh
    }
}
