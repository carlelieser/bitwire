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

/// Probes sources and opens byte ranges: HTTP, FTP, and protocol plugins.
#[async_trait]
pub trait ProtocolPort: Send + Sync {
    /// The registry id, such as `http`.
    fn id(&self) -> AdapterId;

    fn handles(&self, locator: &Locator) -> Handles;

    /// The swarm this adapter joins, for a protocol of peers rather than
    /// byte ranges (ARCHITECTURE §6.3); `None` by default.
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

    /// The attempt or probe that fetched from `source` ended: forget what
    /// was kept for its later requests, such as how its server asked for a
    /// sign-in. Nothing by default.
    fn release(&self, source: SourceId) {
        let _ = source;
    }
}

/// What a probe learned about a source.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Probe {
    pub size: Option<u64>,
    pub has_ranges: bool,
    pub validator: Option<Validator>,
    pub suggested_name: Option<String>,
    pub mime: Option<Mime>,
    /// Whole-file digests: `Repr-Digest`, or the obsolete `Digest`.
    pub digests: Vec<Checksum>,
    pub max_connections_hint: Option<u16>,
    pub modified: Option<Timestamp>,
    /// Replaces the source's state for later opens.
    pub state: Option<SourceState>,
    /// Where the source's redirects ended, when it redirected.
    pub redirected_to: Option<Locator>,
    /// The response's status and headers, with what may be secret withheld.
    pub response: Option<ProbeResponse>,
}

/// The bytes of one opened range, pulled chunk by chunk.
#[async_trait]
pub trait ByteStream: Send {
    /// The next chunk, or `None` at the end of the range.
    async fn next_chunk(&mut self) -> Result<Option<Bytes>, ProtocolError>;

    /// What the response says its content hashes to (`Content-Digest`,
    /// `Content-MD5`); `None` when it says nothing.
    fn content_digests(&self) -> Option<&ContentDigests>;

    /// The URL that answered, after redirects; `None` when the adapter
    /// cannot tell.
    fn answered_by(&self) -> Option<&Url>;
}

/// Digests of one response's content and the bytes of the file it holds.
/// They can be checked only once every one of those bytes was read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentDigests {
    pub covers: Range<u64>,
    pub digests: Vec<(Algorithm, Digest)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProtocolError {
    Failed(AdapterFailure),
    /// The job pauses with `input_required` until the form is answered.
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
