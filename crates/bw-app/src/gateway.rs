//! The one way the engine reaches a protocol adapter (ARCHITECTURE §7.2):
//! a request is sent only under a [`Permit`] of the connection caps, to
//! the source the permit was granted for, and holds the permit until its
//! response ends, so one permit backs one request at a time. A reply with
//! `Retry-After` quiets the host before the gateway hands the permit back.

use std::marker::PhantomData;
use std::ops::{Deref, DerefMut, Range};
use std::sync::Arc;

use bw_core::ids::SourceId;
use bw_core::locator::{Handles, Locator};
use bw_core::ports::{ByteStream, Probe, ProtocolError, ProtocolPort, SwarmPort};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions};
use bw_core::validator::Validator;

use crate::caps::Permit;

/// A protocol adapter the engine sends requests through.
#[derive(Clone)]
pub(crate) struct Gateway(Arc<dyn ProtocolPort>);

/// What a probe asks of the permit's source.
pub(crate) struct Probing<'a> {
    pub context: &'a RequestContext,
    pub options: RequestOptions,
}

/// What a range request asks of the permit's source.
pub(crate) struct Ask {
    pub context: RequestContext,
    pub options: RequestOptions,
    pub range: Range<u64>,
    pub validator: Option<Validator>,
}

/// A response being read under the permit that backs it.
pub(crate) struct Response<'p> {
    stream: Box<dyn ByteStream>,
    _permit: PhantomData<&'p mut Permit>,
}

impl<'p> Response<'p> {
    fn under(_permit: &'p mut Permit, stream: Box<dyn ByteStream>) -> Self {
        Self {
            stream,
            _permit: PhantomData,
        }
    }

    /// The same response, its stream wrapped by `wrap`.
    pub fn map(self, wrap: impl FnOnce(Box<dyn ByteStream>) -> Box<dyn ByteStream>) -> Self {
        Self {
            stream: wrap(self.stream),
            _permit: PhantomData,
        }
    }
}

impl Deref for Response<'_> {
    type Target = dyn ByteStream;

    fn deref(&self) -> &Self::Target {
        &*self.stream
    }
}

impl DerefMut for Response<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut *self.stream
    }
}

impl Gateway {
    pub fn new(protocol: Arc<dyn ProtocolPort>) -> Self {
        Self(protocol)
    }

    pub fn handles(&self, locator: &Locator) -> Handles {
        self.0.handles(locator)
    }

    /// The adapter's swarm, which paces its own peers rather than taking
    /// permits (ARCHITECTURE §6.3).
    pub fn swarm(&self) -> Option<&dyn SwarmPort> {
        self.0.swarm()
    }

    /// Lets the adapter forget what it kept for `source`.
    pub fn release(&self, source: SourceId) {
        self.0.release(source);
    }

    /// Probes the permit's source, holding the permit until this returns;
    /// a `Retry-After` reply has quieted the host by then.
    pub async fn probe(&self, permit: &mut Permit, probing: Probing<'_>) -> Result<Probe, ProtocolError> {
        let probed = self
            .0
            .probe(permit.source(), probing.context, probing.options)
            .await;
        if let Err(error) = &probed {
            permit.hold_back(error);
        }
        probed
    }

    /// Opens `ask` of the permit's source; the response holds the permit
    /// until it drops. A `Retry-After` reply has quieted the host by the
    /// time this returns.
    pub async fn open<'p>(&self, permit: &'p mut Permit, ask: Ask) -> Result<Response<'p>, ProtocolError> {
        let request = RangeRequest {
            source: permit.source().clone(),
            context: ask.context,
            options: ask.options,
            range: ask.range,
            validator: ask.validator,
        };
        match self.0.open(request).await {
            Ok(stream) => Ok(Response::under(permit, stream)),
            Err(error) => {
                permit.hold_back(&error);
                Err(error)
            }
        }
    }
}
