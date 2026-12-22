//! The conflict policy a job keeps.

use crate::path::ConflictPolicy;

/// The conflict policy a job keeps from `job.add`, its own or
/// `storage.conflict` as it was then, so a later change to the setting
/// never changes what the job does to an existing file (ARCHITECTURE §7.5).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JobConflict {
    pub policy: ConflictPolicy,
    /// A stored policy this version does not know, as stored: the job acts
    /// under `Fail`, the safest, and saving it again keeps the value.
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
