use std::fmt;
use std::ops::Range;

use async_trait::async_trait;
use bytes::Bytes;
use mime::Mime;
use url::Url;

use super::{AdapterFailure, InputForm, SwarmPort};
use crate::checksum::{Algorithm, Checksum, Digest};
use crate::ids::{AdapterId, SourceId};
use crate::locator::{Handles, Locator};
use crate::request::{RangeRequest, RequestContext, RequestOptions, SourceRef, SourceState};
use crate::response::ProbeResponse;
use crate::time::Timestamp;
use crate::validator::Validator;

#[async_trait]
pub trait ProtocolPort: Send + Sync {
    fn id(&self) -> AdapterId;

    fn handles(&self, locator: &Locator) -> Handles;

    fn swarm(&self) -> Option<&dyn SwarmPort> {
        None
    }

    async fn probe(
        &self,
        source: &SourceRef,
        context: &RequestContext,
        options: RequestOptions,
    ) -> Result<Probe, ProtocolError>;

    async fn open(&self, request: RangeRequest) -> Result<Box<dyn ByteStream>, ProtocolError>;

    /// Forget what was kept for the source's later requests, such as its sign-in challenge.
    fn release(&self, source: SourceId) {
        let _ = source;
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Probe {
    pub size: Option<u64>,
    pub has_ranges: bool,
    pub validator: Option<Validator>,
    pub suggested_name: Option<String>,
    pub mime: Option<Mime>,
    /// `Repr-Digest`, or the obsolete `Digest`.
    pub digests: Vec<Checksum>,
    pub max_connections_hint: Option<u16>,
    pub modified: Option<Timestamp>,
    pub state: Option<SourceState>,
    pub redirected_to: Option<Locator>,
    pub response: Option<ProbeResponse>,
}

#[async_trait]
pub trait ByteStream: Send {
    async fn next_chunk(&mut self) -> Result<Option<Bytes>, ProtocolError>;

    fn content_digests(&self) -> Option<&ContentDigests>;

    fn answered_by(&self) -> Option<&Url>;
}

/// Checked only once every byte of the file was read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentDigests {
    pub covers: Range<u64>,
    pub digests: Vec<(Algorithm, Digest)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProtocolError {
    Failed(AdapterFailure),
    NeedsInput(InputForm),
}

impl From<AdapterFailure> for ProtocolError {
    fn from(failure: AdapterFailure) -> Self {
        Self::Failed(failure)
    }
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Failed(failure) => write!(formatter, "protocol adapter failed: {failure}"),
            Self::NeedsInput(_) => formatter.write_str("protocol adapter needs user input"),
        }
    }
}

impl std::error::Error for ProtocolError {}
