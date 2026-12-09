use super::StepIndex;

/// Work the application layer must carry out after a transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Effect {
    ProbeSources,
    RunResolvers,
    StartTransfer,
    StopTransfer,
    /// Persist the segment map so progress survives a crash.
    Checkpoint,
    ScheduleRetry,
    CancelRetry,
    /// Cancel an in-flight probe, resolution, verification, or post-processing step.
    CancelWork,
    VerifyAndFinalize,
    /// Run one post-processing step.
    RunStep {
        step: StepIndex,
    },
    /// Discard downloaded bytes before the automatic restart after a digest mismatch.
    ResetProgress,
}
