#![allow(dead_code)]

use bw_core::job::{Event, Failure, JobErrorKind, PauseReason, ResumeScope, State, StepIndex};

pub const REASONS: [PauseReason; 5] = [
    PauseReason::User,
    PauseReason::All,
    PauseReason::Queue,
    PauseReason::DiskFull,
    PauseReason::AdapterDisabled,
];

pub const SCOPES: [ResumeScope; 3] = [ResumeScope::Job, ResumeScope::All, ResumeScope::Queue];

pub const LATER_STEP: StepIndex = StepIndex(2);

pub const TRANSFER_FAILURE: State = State::Failed(Failure {
    kind: JobErrorKind::Network,
    failed_step: None,
});

pub const STEP_FAILURE: State = State::Failed(Failure {
    kind: JobErrorKind::ArchivePassword,
    failed_step: Some(LATER_STEP),
});

/// One representative of every state, with every pause reason.
pub fn all_states() -> Vec<State> {
    let mut states = vec![
        State::Queued,
        State::Starting,
        State::Resolving,
        State::Active,
        State::Waiting,
        State::Verifying,
        State::PostProcessing {
            from_step: StepIndex::FIRST,
        },
        State::PostProcessing {
            from_step: LATER_STEP,
        },
        State::Complete,
        TRANSFER_FAILURE,
        STEP_FAILURE,
    ];
    states.extend(REASONS.map(State::Paused));
    states
}

/// One representative of every event, with every pause reason and resume scope.
pub fn all_events() -> Vec<Event> {
    let mut events = vec![
        Event::SlotGranted,
        Event::ResolverNeeded,
        Event::Resolved,
        Event::ProbeSucceeded,
        Event::Stalled,
        Event::WaitEnded,
        Event::BytesComplete,
        Event::Verified,
        Event::DigestMismatch { has_restarted: false },
        Event::DigestMismatch { has_restarted: true },
        Event::StepsSucceeded,
        Event::StepFailed {
            step: LATER_STEP,
            kind: JobErrorKind::ArchivePassword,
        },
        Event::Fatal(JobErrorKind::Network),
        Event::Retry,
        Event::RefreshSource,
    ];
    events.extend(REASONS.map(Event::Pause));
    events.extend(SCOPES.map(Event::Resume));
    events
}
