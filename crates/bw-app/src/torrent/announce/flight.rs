//! One announce in flight: it waits for a permit under the engine's cap,
//! then for the tracker, at most [`ANNOUNCE_DEADLINE`] on the clock.

use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use bw_core::torrent::announce::{Announce, AnnounceReply, TrackerError, TrackerErrorKind};
use url::Url;

use super::Announcer;
use super::tiers::Seat;

/// The longest one announce may take once sent, whatever the tracker
/// client's own timeouts.
pub(crate) const ANNOUNCE_DEADLINE: Duration = Duration::from_secs(4 * 60);
/// The longest a leaving session spends telling its trackers.
pub(crate) const LEAVE_DEADLINE: Duration = Duration::from_secs(5);

type Reply = Pin<Box<dyn Future<Output = Result<AnnounceReply, TrackerError>> + Send>>;

/// Which tracker an announce goes to, for which hash.
pub(super) struct Target {
    pub seat: Seat,
    pub hash: usize,
    pub url: Url,
}

pub(super) struct Flight {
    pub target: Target,
    reply: Reply,
}

impl Flight {
    /// The tracker's answer; cancel-safe, as the announce stays in flight.
    pub async fn reply(&mut self) -> Result<AnnounceReply, TrackerError> {
        (&mut self.reply).await
    }

    pub async fn into_reply(mut self) -> Result<AnnounceReply, TrackerError> {
        self.reply().await
    }
}

impl Announcer {
    pub(super) fn send(&self, target: Target, announce: Announce) -> Flight {
        let tracker = std::sync::Arc::clone(&self.announcing.tracker);
        let permits = std::sync::Arc::clone(&self.announcing.permits);
        let clock = std::sync::Arc::clone(&self.clock);
        let url = target.url.clone();
        let reply = Box::pin(async move {
            let Ok(_permit) = permits.acquire_owned().await else {
                return Err(unreachable("the engine is stopping"));
            };
            tokio::select! {
                biased;
                reply = tracker.announce(&url, &announce) => reply,
                () = clock.sleep(ANNOUNCE_DEADLINE) => Err(unreachable("the tracker sent nothing in time")),
            }
        });
        Flight { target, reply }
    }
}

fn unreachable(message: &str) -> TrackerError {
    TrackerError::new(TrackerErrorKind::Unreachable, message)
}
