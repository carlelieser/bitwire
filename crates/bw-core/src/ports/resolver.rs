use std::fmt;

use async_trait::async_trait;
use mime::Mime;
use url::Url;

use super::{AdapterFailure, InputForm};
use crate::checksum::Checksum;
use crate::ids::AdapterId;
use crate::locator::{Handles, Locator};
use crate::request::{RequestContext, Secret, SourceState};
use crate::time::Timestamp;

/// Turns a locator (page URL, Metalink, playlist, local file, magnet) into
/// resources (ARCHITECTURE §6.5, PLUGINS §5.2).
#[async_trait]
pub trait ResolverPort: Send + Sync {
    fn id(&self) -> AdapterId;

    fn handles(&self, locator: &Locator) -> Handles;

    /// Whether this resolver accepts a URL whose probe reported `mime`.
    fn handles_mime(&self, _mime: &Mime) -> bool {
        false
    }

    async fn resolve(&self, request: ResolveRequest) -> Result<Resolution, ResolveError>;
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResolveRequest {
    pub input: Locator,
    pub context: RequestContext,
    /// Set when the job returned to `Resolving` because of the probed MIME type.
    pub probed_mime: Option<Mime>,
    /// Nesting level: 0 for the job's input, up to 3 for resolvable resources.
    pub depth: u8,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Resolution {
    pub title: Option<String>,
    pub resources: Vec<ResolvedResource>,
    /// Suggested post-processing steps, appended unless a rule sets `post`.
    pub post: Vec<StepRef>,
    pub meta: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedResource {
    pub name: String,
    /// Location below the job's folder; sanitized before use.
    pub relative_path: Option<String>,
    pub locator: Locator,
    pub size: Option<u64>,
    pub mime: Option<Mime>,
    pub checksums: Vec<Checksum>,
    pub signature_url: Option<Url>,
    pub headers: Vec<(String, Secret)>,
    pub mirrors: Vec<Locator>,
    /// Re-resolve before opening within 60 s of this instant.
    pub expires_at: Option<Timestamp>,
    /// Pass this resource through resolver selection again.
    pub is_resolvable: bool,
    pub state: Option<SourceState>,
}

impl ResolvedResource {
    /// A plain resource: one locator, nothing else known.
    pub fn new(name: impl Into<String>, locator: Locator) -> Self {
        Self {
            name: name.into(),
            relative_path: None,
            locator,
            size: None,
            mime: None,
            checksums: Vec::new(),
            signature_url: None,
            headers: Vec::new(),
            mirrors: Vec::new(),
            expires_at: None,
            is_resolvable: false,
            state: None,
        }
    }
}

/// A post-processing step by name, such as `extract` or `plugin:<id>/<name>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepRef {
    pub step: String,
    pub options: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResolveError {
    /// Pass the input to the next candidate resolver.
    NotApplicable,
    Failed(AdapterFailure),
    /// The job pauses with `input_required` until the form is answered.
    NeedsInput(InputForm),
}

impl fmt::Display for ResolveError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotApplicable => formatter.write_str("resolver does not apply to this input"),
            Self::Failed(failure) => write!(formatter, "resolver failed: {failure}"),
            Self::NeedsInput(_) => formatter.write_str("resolver needs user input"),
        }
    }
}

impl std::error::Error for ResolveError {}
