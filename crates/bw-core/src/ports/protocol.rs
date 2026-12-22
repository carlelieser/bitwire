use std::fmt;

use async_trait::async_trait;
use bytes::Bytes;
use mime::Mime;

use super::{AdapterFailure, InputForm};
use crate::checksum::Checksum;
use crate::ids::AdapterId;
use crate::locator::{Handles, Locator};
use crate::request::{RangeRequest, RequestContext, RequestOptions, SourceRef, SourceState};
use crate::time::Timestamp;
use crate::validator::Validator;

/// Probes sources and opens byte ranges: HTTP, FTP, and protocol plugins.
#[async_trait]
pub trait ProtocolPort: Send + Sync {
    /// The registry id, such as `http`.
    fn id(&self) -> AdapterId;

    fn handles(&self, locator: &Locator) -> Handles;

    async fn probe(
        &self,
        source: &SourceRef,
        context: &RequestContext,
        options: RequestOptions,
    ) -> Result<Probe, ProtocolError>;

    async fn open(&self, request: RangeRequest) -> Result<Box<dyn ByteStream>, ProtocolError>;
}

/// What a probe learned about a source.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Probe {
    pub size: Option<u64>,
    pub has_ranges: bool,
    pub validator: Option<Validator>,
    pub suggested_name: Option<String>,
    pub mime: Option<Mime>,
    /// `Repr-Digest`, `Content-MD5`, and similar.
    pub digests: Vec<Checksum>,
    pub max_connections_hint: Option<u16>,
    pub modified: Option<Timestamp>,
    /// Replaces the source's state for later opens.
    pub state: Option<SourceState>,
    /// Where the source's redirects ended, when it redirected.
    pub redirected_to: Option<Locator>,
}

/// The bytes of one opened range, pulled chunk by chunk.
#[async_trait]
pub trait ByteStream: Send {
    /// The next chunk, or `None` at the end of the range.
    async fn next_chunk(&mut self) -> Result<Option<Bytes>, ProtocolError>;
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
