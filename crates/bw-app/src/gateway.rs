//! Requests go out only under a connection-cap [`Permit`], held until the
//! response ends, so one permit backs one request at a time.

use std::marker::PhantomData;
use std::ops::{Deref, DerefMut, Range};
use std::sync::Arc;

use bw_core::ids::SourceId;
use bw_core::locator::{Handles, Locator};
use bw_core::ports::{ByteStream, Probe, ProtocolError, ProtocolPort, SwarmPort};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions};
use bw_core::validator::Validator;

use crate::caps::Permit;

#[derive(Clone)]
pub(crate) struct Gateway(Arc<dyn ProtocolPort>);

pub(crate) struct Probing<'a> {
    pub context: &'a RequestContext,
    pub options: RequestOptions,
}

pub(crate) struct Ask {
    pub context: RequestContext,
    pub options: RequestOptions,
    pub range: Range<u64>,
    pub validator: Option<Validator>,
}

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

    /// A swarm paces its own peers rather than taking permits.
    pub fn swarm(&self) -> Option<&dyn SwarmPort> {
        self.0.swarm()
    }

    pub fn release(&self, source: SourceId) {
        self.0.release(source);
    }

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
