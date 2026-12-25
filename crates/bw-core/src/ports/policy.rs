use std::collections::BTreeMap;
use std::fmt;

use serde_json::{Map, Value};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ManagedPolicy {
    pub origin: String,
    pub values: Map<String, Value>,
    /// Values the system keeps as text, such as a registry string for a number.
    /// A key is here or in `values`, not both.
    pub texts: BTreeMap<String, String>,
}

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

pub trait PolicyPort: Send + Sync + fmt::Debug {
    /// The engine does not start with a policy it cannot read.
    fn read(&self) -> Result<Option<ManagedPolicy>, PolicyError>;
}
