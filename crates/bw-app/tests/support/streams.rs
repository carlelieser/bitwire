//! Which streams of the gated protocol are open, by URL.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Which streams are open, by URL.
#[derive(Default)]
pub(super) struct Streams {
    pub(super) live: HashMap<String, usize>,
    pub(super) peak: usize,
}

impl Streams {
    pub(super) fn opened(&mut self, url: &str) {
        *self.live.entry(url.to_owned()).or_default() += 1;
        self.peak = self.peak.max(self.live.values().sum());
    }
}

/// Counts a stream as open until it is dropped.
pub(super) struct Tracked {
    pub(super) streams: Arc<Mutex<Streams>>,
    pub(super) url: String,
}

impl Drop for Tracked {
    fn drop(&mut self) {
        let mut streams = self.streams.lock().expect("lock");
        if let Some(live) = streams.live.get_mut(&self.url) {
            *live -= 1;
        }
    }
}
