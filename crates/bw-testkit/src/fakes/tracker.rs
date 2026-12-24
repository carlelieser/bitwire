//! A tracker port that answers from a script and remembers every announce,
//! so engine tests see when and what the engine announced without a
//! network. A test can hold a tracker's answers to see how many announces
//! are in flight at once, and wait for the next announce instead of
//! polling.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use bw_core::ports::{ClockPort, TrackerPort};
use bw_core::torrent::announce::{Announce, AnnounceReply, TrackerError};
use tokio::sync::watch;
use url::Url;

use super::Changes;

/// One announce the fake received.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Announced {
    pub tracker: Url,
    pub announce: Announce,
    /// When it came, on the fake's clock; `None` for a fake without one.
    pub at: Option<Instant>,
}

/// Answers each tracker with its scripted results in order, then with
/// [`FakeTracker::DEFAULT_INTERVAL`] and no peers.
#[derive(Default)]
pub struct FakeTracker {
    inner: Mutex<Inner>,
    clock: Option<Arc<dyn ClockPort>>,
    /// The trackers whose answers wait until released.
    held: watch::Sender<HashSet<String>>,
    changes: Changes,
}

#[derive(Debug, Default)]
struct Inner {
    scripts: HashMap<String, VecDeque<Result<AnnounceReply, TrackerError>>>,
    announced: Vec<Announced>,
    in_flight: usize,
    most_in_flight: usize,
}

impl FakeTracker {
    pub const DEFAULT_INTERVAL: Duration = Duration::from_secs(1800);

    /// A fake that notes when each announce came on `clock`.
    pub fn on(clock: Arc<dyn ClockPort>) -> Self {
        Self {
            clock: Some(clock),
            ..Self::default()
        }
    }

    /// Queues `result` as the next answer of `tracker`.
    pub fn answer(&self, tracker: &Url, result: Result<AnnounceReply, TrackerError>) {
        let mut inner = self.lock();
        let script = inner.scripts.entry(tracker.to_string()).or_default();
        script.push_back(result);
    }

    /// Every announce so far, in the order received.
    pub fn announced(&self) -> Vec<Announced> {
        self.lock().announced.clone()
    }

    /// Makes `tracker`'s answers wait until [`FakeTracker::release`].
    pub fn hold(&self, tracker: &Url) {
        self.held.send_modify(|held| {
            held.insert(tracker.to_string());
        });
    }

    /// Lets every held answer go, and every later one.
    pub fn release(&self) {
        self.held.send_modify(HashSet::clear);
    }

    /// Announces received and not answered yet, now and at most at once.
    pub fn in_flight(&self) -> (usize, usize) {
        let inner = self.lock();
        (inner.in_flight, inner.most_in_flight)
    }

    /// Sees every announce received, and every one answered, after this call.
    pub fn changes(&self) -> watch::Receiver<u64> {
        self.changes.subscribe()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().expect("fake tracker lock")
    }

    fn receive(&self, tracker: &Url, announce: &Announce) {
        let mut inner = self.lock();
        inner.announced.push(Announced {
            tracker: tracker.clone(),
            announce: announce.clone(),
            at: self.clock.as_ref().map(|clock| clock.now()),
        });
        inner.in_flight += 1;
        inner.most_in_flight = inner.most_in_flight.max(inner.in_flight);
        drop(inner);
        self.changes.report();
    }

    fn reply(&self, tracker: &Url) -> Result<AnnounceReply, TrackerError> {
        let mut inner = self.lock();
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

/// Counts an announce out of flight however it ends, dropped included.
struct Answering<'a>(&'a FakeTracker);

impl Drop for Answering<'_> {
    fn drop(&mut self) {
        self.0.lock().in_flight -= 1;
        self.0.changes.report();
    }
}

#[async_trait]
impl TrackerPort for FakeTracker {
    async fn announce(&self, tracker: &Url, announce: &Announce) -> Result<AnnounceReply, TrackerError> {
        self.receive(tracker, announce);
        let _answering = Answering(self);
        let mut held = self.held.subscribe();
        let key = tracker.to_string();
        // The sender lives in `self`, so the wait ends only on release.
        drop(held.wait_for(|held| !held.contains(&key)).await);
        self.reply(tracker)
    }
}
