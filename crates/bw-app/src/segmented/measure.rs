use std::time::Instant;

use super::Connections;
use super::adapt::Change;
use crate::live::{ConnectionInfo, ConnectionStatus};

impl Connections {
    /// While the limiter holds the job back the speeds are the limit's, so no
    /// connection is judged slow and the count holds.
    pub fn sample(&mut self, now: Instant) {
        let elapsed = now.saturating_duration_since(self.sampled_at).as_millis().max(1);
        self.sampled_at = now;
        for link in self.links.values_mut() {
            let read = link.read.bytes();
            let gained = u128::from(read - link.sampled);
            link.bytes_per_second = u64::try_from(gained * 1_000 / elapsed).unwrap_or(u64::MAX);
            link.sampled = read;
        }
        let (was_paced, waits) = (self.is_paced, self.pace.waits());
        self.is_paced = waits != self.waits;
        self.waits = waits;
        self.paced_cap = self.pace.most_connections(self.stall_after / 2);
        if self.is_paced {
            self.trim();
        } else {
            if was_paced {
                self.adapt.probe_again(now);
            }
            self.judge(now);
        }
        self.fill(now);
        self.publish();
    }

    fn judge(&mut self, now: Instant) {
        self.replace_slow(now);
        let total = self.active().map(|(_, link)| link.bytes_per_second).sum();
        if self.adapt.observe(total, now, &self.tuning) == Change::Drop
            && let Some(id) = self.slowest()
        {
            self.retire(id);
        }
    }

    pub(super) fn publish(&self) {
        let now = self.clock.now();
        let running = self.active().map(|(_, link)| ConnectionInfo {
            status: link.status(now, self.stall_after),
            remaining: link.segment.remaining(),
            bytes_per_second: link.bytes_per_second,
            is_racer: link.is_racer,
            retries: link.retries,
        });
        let waiting = self.retrying.iter().map(|retrying| ConnectionInfo {
            status: ConnectionStatus::Retrying,
            remaining: retrying.pending.range.clone(),
            bytes_per_second: 0,
            is_racer: false,
            retries: retrying.pending.retries,
        });
        self.fetch.progress.set_links(running.chain(waiting).collect());
        self.fetch.progress.set_target(self.allowed());
    }
}
