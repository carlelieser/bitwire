//! The one way the engine reaches a protocol adapter (ARCHITECTURE §7.2):
//! a request is sent only with a [`Permit`] of the connection caps, which
//! its sender holds until the response ends.

use std::sync::Arc;

use bw_core::ids::SourceId;
use bw_core::locator::{Handles, Locator};
use bw_core::ports::{ByteStream, Probe, ProtocolError, ProtocolPort};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef};

use crate::caps::Permit;

/// A protocol adapter the engine sends requests through.
#[derive(Clone)]
pub(crate) struct Gateway(Arc<dyn ProtocolPort>);

/// What a probe asks of a source.
pub(crate) struct Probing<'a> {
    pub source: &'a SourceRef,
    pub context: &'a RequestContext,
    pub options: RequestOptions,
}

impl Gateway {
    pub fn new(protocol: Arc<dyn ProtocolPort>) -> Self {
        Self(protocol)
    }

    pub fn handles(&self, locator: &Locator) -> Handles {
        self.0.handles(locator)
    }

    /// Lets the adapter forget what it kept for `source`.
    pub fn release(&self, source: SourceId) {
        self.0.release(source);
    }

    /// Probes under `permit`, which the caller keeps until this returns.
    pub async fn probe(&self, permit: &Permit, probing: Probing<'_>) -> Result<Probe, ProtocolError> {
        let _ = permit;
        self.0
            .probe(probing.source, probing.context, probing.options)
            .await
    }

    /// Opens `request` under `permit`, which the caller keeps until it
    /// drops the stream.
    pub async fn open(
        &self,
        permit: &Permit,
        request: RangeRequest,
    ) -> Result<Box<dyn ByteStream>, ProtocolError> {
        let _ = permit;
        self.0.open(request).await
    }
}
