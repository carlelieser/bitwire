//! libtorrent reports only the torrents whose counts changed, so the last
//! totals it gave are repeated for the rest.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bw_core::ports::ClockPort;

use super::{Alert, Stats, TorrentId, lock};

const EVERY: Duration = Duration::from_secs(1);

pub(super) struct Repeat {
    clock: Arc<dyn ClockPort>,
    state: Mutex<State>,
}

struct State {
    next: Instant,
    last: HashMap<TorrentId, Stats>,
}

impl Repeat {
    pub(super) fn new(clock: Arc<dyn ClockPort>) -> Self {
        let next = clock.now() + EVERY;
        let last = HashMap::new();
        Self {
            clock,
            state: Mutex::new(State { next, last }),
        }
    }

    pub(super) fn keep(&self, alerts: &mut Vec<Alert>, is_added: impl Fn(TorrentId) -> bool) {
        let mut state = lock(&self.state);
        alerts.retain(|alert| match alert {
            Alert::Stats(id, stats) => {
                if is_added(*id) {
                    state.last.insert(*id, *stats);
                }
                false
            }
            _ => true,
        });
    }

    pub(super) fn round(&self, mut ids: Vec<TorrentId>) -> Option<Vec<Alert>> {
        let mut state = lock(&self.state);
        let now = self.clock.now();
        if now < state.next {
            return None;
        }
        state.next = now + EVERY;
        ids.sort();
        let stats = ids.into_iter().map(|id| {
            let last = state.last.get(&id).copied().unwrap_or_default();
            Alert::Stats(id, last)
        });
        Some(stats.collect())
    }

    pub(super) async fn due(&self) {
        let next = lock(&self.state).next;
        let wait = next.saturating_duration_since(self.clock.now());
        self.clock.sleep(wait).await;
    }

    pub(super) fn forget(&self, id: TorrentId) {
        lock(&self.state).last.remove(&id);
    }
}
