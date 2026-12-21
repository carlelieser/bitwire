//! Giving up on a server that sends nothing.

use std::sync::Arc;
use std::time::Duration;

use url::Url;

use bw_core::ports::{AdapterFailure, ClockPort};

use crate::failure;

/// The clock a request waits on, and how long each wait for a response or
/// for the next body bytes may last.
#[derive(Clone)]
pub(crate) struct Patience {
    pub clock: Arc<dyn ClockPort>,
    pub read_timeout: Option<Duration>,
}

impl Patience {
    /// What `work` yields, or a transient failure naming `url` once the read
    /// timeout passes first. Bytes that are ready win over a timeout due at
    /// the same moment.
    pub async fn wait<T>(&self, url: &Url, work: impl Future<Output = T>) -> Result<T, AdapterFailure> {
        let Some(timeout) = self.read_timeout else {
            return Ok(work.await);
        };
        tokio::select! {
            biased;
            output = work => Ok(output),
            () = self.clock.sleep(timeout) => Err(failure::silent(url, timeout)),
        }
    }
}
