use super::StepIndex;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Effect {
    ProbeSources,
    RunResolvers,
    StartTransfer,
    StopTransfer,
    Checkpoint,
    ScheduleRetry,
    CancelRetry,
    CancelWork,
    VerifyAndFinalize,
    RunStep {
        step: StepIndex,
    },
    ResetProgress,
}
