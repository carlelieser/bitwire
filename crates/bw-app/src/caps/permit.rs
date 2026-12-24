//! A connection's places under both caps, and what quiets its host.

use std::pin::Pin;
use std::sync::Arc;

use bw_core::ports::{ClockPort, ProtocolError};
use bw_core::request::SourceRef;

use super::cap::Place;
use crate::quiet::HostQuiet;
use crate::retry::Backoff;

/// One connection's place under both caps, granted for requests to one
/// source: a request takes its source from the permit, so it counts
/// against the host of the link it is sent for, whatever a redirect does.
/// Dropping it frees both places.
pub(crate) struct Permit {
    pub(super) _host: Option<Place>,
    pub(super) _global: Place,
    pub(super) source: Arc<SourceRef>,
    pub(super) quieting: Option<Quieting>,
}

/// What quiets a host after a `Retry-After`.
#[derive(Clone)]
pub(super) struct Quieting {
    pub(super) quiet: HostQuiet,
    pub(super) backoff: Backoff,
    pub(super) clock: Arc<dyn ClockPort>,
}

impl Permit {
    /// The source every request under this permit is sent for.
    pub fn source(&self) -> &SourceRef {
        &self.source
    }

    /// Quiets the permit's host for every request when `error` carries a
    /// `Retry-After`. The permit still holds its place, so no request
    /// waiting for it sends before the period is in force.
    pub fn hold_back(&self, error: &ProtocolError) {
        let (Some(quieting), ProtocolError::Failed(failure)) = (&self.quieting, error) else {
            return;
        };
        let now = quieting.clock.now();
        quieting.quiet.hold_back(failure, now, &quieting.backoff);
    }
}

/// A permit being waited for, in line behind earlier requests.
pub(crate) type Acquiring = Pin<Box<dyn Future<Output = Permit> + Send>>;
