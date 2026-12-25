use crate::path::ConflictPolicy;

/// The conflict policy a job keeps from `job.add`, so a later change to
/// `storage.conflict` never changes what the job does to an existing file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JobConflict {
    pub policy: ConflictPolicy,
    /// Unknown to this version: the job acts under `Fail`, the safest, and
    /// saving keeps the value.
    pub unknown: Option<String>,
}

impl From<ConflictPolicy> for JobConflict {
    fn from(policy: ConflictPolicy) -> Self {
        Self {
            policy,
            unknown: None,
        }
    }
}
