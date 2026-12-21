//! When a copied link is offered (FEATURES F-1.2): not twice within ten
//! minutes, and not when it is already a job.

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
    /// The links worth offering at `now`, which are then counted as offered.
    /// A link a job has is left out and not counted.
    pub fn fresh(
        &mut self,
        links: Vec<CopiedLink>,
        now: Instant,
        is_job: impl Fn(&str) -> bool,
    ) -> Vec<CopiedLink> {
        self.offered_at.retain(|_, at| now.duration_since(*at) < REOFFER);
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
