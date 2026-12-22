//! Which jobs a `job.*` command changes.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::job::JobState;

/// The jobs a command changes: give `ids` or `filter`, not both.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Selection {
    /// These jobs. When an id is unknown, no job changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ids: Option<Vec<String>>,
    /// Every job that matches now, except those the command does not apply
    /// to in their state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<JobFilter>,
}

/// Jobs that match every field given; at least one is needed.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct JobFilter {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<JobState>,
    /// Queue id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queue: Option<String>,
    /// Category id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
}

impl Selection {
    pub fn ids(ids: &[String]) -> Self {
        Self {
            ids: Some(ids.to_vec()),
            filter: None,
        }
    }

    pub fn matching(filter: JobFilter) -> Self {
        Self {
            ids: None,
            filter: Some(filter),
        }
    }
}
