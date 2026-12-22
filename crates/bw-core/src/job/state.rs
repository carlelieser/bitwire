use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::JobErrorKind;

/// Why a job is paused. Resume scopes match on it, so `engine.resumeAll`
/// never resumes a job the user paused individually.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "PausedReason")]
pub enum PauseReason {
    /// `job.pause`.
    User,
    /// `engine.pauseAll`.
    All,
    /// `queue.pause`.
    Queue,
    DiskFull,
    AdapterDisabled,
    /// A plugin returned `needs-input`; `job.answer` resumes the job.
    InputRequired,
}

impl PauseReason {
    pub const ALL: [Self; 6] = [
        Self::User,
        Self::All,
        Self::Queue,
        Self::DiskFull,
        Self::AdapterDisabled,
        Self::InputRequired,
    ];

    /// The wire name used by the RPC API as `pausedReason`.
    pub fn name(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::All => "all",
            Self::Queue => "queue",
            Self::DiskFull => "disk_full",
            Self::AdapterDisabled => "adapter_disabled",
            Self::InputRequired => "input_required",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|reason| reason.name() == name)
    }
}

/// Position of a step in a job's post-processing pipeline.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct StepIndex(pub u16);

impl StepIndex {
    pub const FIRST: Self = Self(0);
}

/// Why a job failed, and the post-processing step to resume from when the
/// failure happened in `PostProcessing`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Failure {
    pub kind: JobErrorKind,
    pub failed_step: Option<StepIndex>,
}

/// Lifecycle state of a job.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum State {
    Queued,
    Starting,
    Resolving,
    Active,
    /// Idle on a timer: no source can progress, or the network is down.
    Waiting,
    Verifying,
    /// Running the post-processing pipeline; `step` is the step in progress.
    PostProcessing {
        step: StepIndex,
    },
    Complete,
    Failed(Failure),
    /// `resume_step` is the post-processing step the job was paused in, if any;
    /// resuming continues there instead of re-queuing the transfer.
    Paused {
        reason: PauseReason,
        resume_step: Option<StepIndex>,
    },
}

impl State {
    /// `Complete` and `Failed` jobs form the history and do no work.
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Complete | Self::Failed(_))
    }
}
