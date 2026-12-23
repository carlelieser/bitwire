//! Which jobs a `job.*` command changes.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::job::JobState;

/// The most job ids one command takes.
pub const MAX_COMMAND_IDS: usize = 250_000;
/// The most entries a command's result lists of the jobs it changed,
/// removed, or skipped; counts say how many there were in all.
pub const MAX_LISTED: usize = 1_000;
/// The most ids a command's result lists of the jobs it changed, removed,
/// or restored, beside their views: about 29 bytes each as JSON, so under
/// 3 MiB.
pub const MAX_LISTED_IDS: usize = 100_000;

/// The jobs a command changes: give `ids` or `filter`, not both.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Selection {
    /// These jobs, at most 250,000. A job that is gone, or that the
    /// command does not apply to in its state, is skipped and listed in
    /// the result's `skipped`; the others change.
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

/// Why a command left a job named in `ids` as it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SkipReason {
    /// No such job, or it was removed before the command reached it.
    Gone,
    /// The command does not apply to the job in its state.
    NotAllowed,
    /// The job is no longer in the state group the call's `expect` names.
    StateChanged,
    /// The batch that held the job failed, and the job is as it was;
    /// `refused` says what refused it.
    Failed,
}

/// What refused the batch of a `failed` job.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RefusedBy {
    /// The state store.
    Store,
    /// The disk.
    Disk,
    /// The engine, as when it is stopping.
    Engine,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SkippedJob {
    pub id: String,
    pub reason: SkipReason,
    /// With `failed` only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<RefusedBy>,
}

/// The jobs named in `ids` that a command left as they were. A command
/// given a `filter` passes over such jobs and lists none.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Skips {
    /// How many it skipped.
    #[serde(default)]
    pub skipped_count: u64,
    /// The first 1,000 it skipped.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skipped: Vec<SkippedJob>,
}
