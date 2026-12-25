use super::{JobErrorKind, PauseReason, StepIndex};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Event {
    SlotGranted,
    ResolverNeeded,
    Resolved,
    ProbeSucceeded,
    Stalled,
    WaitEnded,
    BytesComplete,
    Verified,
    DigestMismatch {
        has_restarted: bool,
    },
    StepSucceeded {
        next: StepIndex,
    },
    StepsSucceeded,
    StepFailed {
        step: StepIndex,
        kind: JobErrorKind,
    },
    Fatal(JobErrorKind),
    Pause(PauseReason),
    Resume(ResumeScope),
    Retry,
    /// `job.refreshSource`.
    RefreshSource,
}

impl Event {
    pub(crate) fn is_interruption(self) -> bool {
        matches!(self, Self::Stalled | Self::Fatal(_) | Self::Pause(_))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ResumeScope {
    Job,
    All,
    Queue,
    Answer,
}

impl ResumeScope {
    pub(crate) fn covers(self, reason: PauseReason) -> bool {
        match self {
            Self::Job => true,
            Self::All => reason == PauseReason::All,
            Self::Queue => reason == PauseReason::Queue,
            Self::Answer => reason == PauseReason::InputRequired,
        }
    }
}
