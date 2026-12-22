use std::collections::BTreeMap;
use std::fmt;

use serde_json::{Map, Value};

/// The settings an administrator fixed for this machine (ARCHITECTURE
/// §12.4), by dotted key such as `connections.per_job`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ManagedPolicy {
    /// Where they were read from: a file path or a registry key.
    pub origin: String,
    pub values: Map<String, Value>,
    /// Keys whose value the system keeps as text, such as a registry string
    /// for a number or a list: read by the key's kind as the text of a
    /// variable is. A key is in `values` or here, not both.
    pub texts: BTreeMap<String, String>,
}

/// A policy that exists and cannot be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PolicyError {
    pub origin: String,
    pub reason: String,
}

impl fmt::Display for PolicyError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.origin, self.reason)
    }
}

impl std::error::Error for PolicyError {}

/// Where the machine's managed policy lives, read once as the engine starts.
pub trait PolicyPort: Send + Sync + fmt::Debug {
    /// `None` when the machine has no policy; an error when it has one that
    /// cannot be read, which the engine does not start without.
    fn read(&self) -> Result<Option<ManagedPolicy>, PolicyError>;
}
