//! A copied link is not offered twice within ten minutes, nor when it is already a job.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::links::CopiedLink;

pub const REOFFER: Duration = Duration::from_secs(10 * 60);

#[derive(Default)]
pub struct Ledger {
    offered_at: HashMap<String, Instant>,
}

impl Ledger {
    pub fn forget_expired(&mut self, now: Instant) {
        self.offered_at.retain(|_, at| now.duration_since(*at) < REOFFER);
    }

    pub fn clear(&mut self) {
        self.offered_at.clear();
    }

    /// The links returned are counted as offered.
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
