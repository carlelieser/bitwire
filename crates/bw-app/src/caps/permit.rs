use std::pin::Pin;
use std::sync::Arc;

use bw_core::ports::{ClockPort, ProtocolError};
use bw_core::request::SourceRef;

use super::cap::Place;
use crate::quiet::HostQuiet;
use crate::retry::Backoff;

/// A request takes its source from the permit, so it counts against the
/// host of the link it is sent for, whatever a redirect does.
pub(crate) struct Permit {
    pub(super) _host: Option<Place>,
    pub(super) _global: Place,
    pub(super) source: Arc<SourceRef>,
    pub(super) quieting: Option<Quieting>,
}

#[derive(Clone)]
pub(super) struct Quieting {
    pub(super) quiet: HostQuiet,
    pub(super) backoff: Backoff,
    pub(super) clock: Arc<dyn ClockPort>,
}

impl Permit {
    pub fn source(&self) -> &SourceRef {
        &self.source
    }

    /// The permit still holds its place, so no request waiting for it sends
    /// before the period is in force.
    pub fn hold_back(&self, error: &ProtocolError) {
        let (Some(quieting), ProtocolError::Failed(failure)) = (&self.quieting, error) else {
            return;
        };
        let now = quieting.clock.now();
        quieting.quiet.hold_back(failure, now, &quieting.backoff);
    }
}

pub(crate) type Acquiring = Pin<Box<dyn Future<Output = Permit> + Send>>;
