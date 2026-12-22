//! Wire types of `job.counts`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::job::JobState;
use crate::ports::JobCounts;

/// `job.counts`'s result: the numbers the sidebar shows, whatever the list
/// is searching or filtering, read together so they agree.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CountsResult {
    /// Every job, history included.
    pub all: u64,
    /// The jobs in each state that has one, in a job's life order. A job
    /// is in exactly one.
    pub states: Vec<StateCount>,
    /// The jobs in each queue that has one, by queue id.
    pub queues: Vec<GroupCount>,
    /// The jobs in each category that has one, by category id; a job whose
    /// category was removed counts under its old id.
    pub categories: Vec<GroupCount>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StateCount {
    pub state: JobState,
    pub count: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GroupCount {
    pub id: String,
    pub count: u64,
}

impl From<&JobCounts> for CountsResult {
    fn from(counts: &JobCounts) -> Self {
        let states = counts.states.iter();
        let queues = counts.queues.iter();
        let categories = counts.categories.iter();
        Self {
            all: counts.all,
            states: states
                .map(|&(state, count)| StateCount { state, count })
                .collect(),
            queues: queues
                .map(|(id, &count)| GroupCount {
                    id: id.to_string(),
                    count,
                })
                .collect(),
            categories: categories
                .map(|(id, &count)| GroupCount {
                    id: id.clone(),
                    count,
                })
                .collect(),
        }
    }
}
