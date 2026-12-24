//! A tracker port that answers from a script and remembers every announce,
//! so engine tests see when and what the engine announced without a
//! network.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::Duration;

use async_trait::async_trait;
use bw_core::ports::TrackerPort;
use bw_core::torrent::announce::{Announce, AnnounceReply, TrackerError};
use url::Url;

/// One announce the fake received.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Announced {
    pub tracker: Url,
    pub announce: Announce,
}

/// Answers each tracker with its scripted results in order, then with
/// [`FakeTracker::DEFAULT_INTERVAL`] and no peers.
#[derive(Debug, Default)]
pub struct FakeTracker {
    inner: Mutex<Inner>,
}

#[derive(Debug, Default)]
struct Inner {
    scripts: HashMap<String, VecDeque<Result<AnnounceReply, TrackerError>>>,
    announced: Vec<Announced>,
}

impl FakeTracker {
    pub const DEFAULT_INTERVAL: Duration = Duration::from_secs(1800);

    /// Queues `result` as the next answer of `tracker`.
    pub fn answer(&self, tracker: &Url, result: Result<AnnounceReply, TrackerError>) {
        let mut inner = self.inner.lock().expect("fake tracker lock");
        inner
            .scripts
            .entry(tracker.to_string())
            .or_default()
            .push_back(result);
    }

    /// Every announce so far, in the order received.
    pub fn announced(&self) -> Vec<Announced> {
        self.inner.lock().expect("fake tracker lock").announced.clone()
    }
}

#[async_trait]
impl TrackerPort for FakeTracker {
    async fn announce(&self, tracker: &Url, announce: &Announce) -> Result<AnnounceReply, TrackerError> {
        let mut inner = self.inner.lock().expect("fake tracker lock");
        inner.announced.push(Announced {
            tracker: tracker.clone(),
            announce: announce.clone(),
        });
        let scripted = inner
            .scripts
            .get_mut(tracker.as_str())
            .and_then(VecDeque::pop_front);
        scripted.unwrap_or_else(|| {
            Ok(AnnounceReply {
                interval: Self::DEFAULT_INTERVAL,
                ..AnnounceReply::default()
            })
        })
    }
}
