#![allow(dead_code)]

pub mod records;

use bw_core::job::{Event, Failure, JobErrorKind, PauseReason, ResumeScope, State, StepIndex};

pub const REASONS: [PauseReason; 6] = [
    PauseReason::User,
    PauseReason::All,
    PauseReason::Queue,
    PauseReason::DiskFull,
    PauseReason::AdapterDisabled,
    PauseReason::InputRequired,
];

pub const SCOPES: [ResumeScope; 4] = [
    ResumeScope::Job,
    ResumeScope::All,
    ResumeScope::Queue,
    ResumeScope::Answer,
];

pub const LATER_STEP: StepIndex = StepIndex(2);

pub const TRANSFER_FAILURE: State = State::Failed(Failure {
    kind: JobErrorKind::Network,
    failed_step: None,
});

pub const STEP_FAILURE: State = State::Failed(Failure {
    kind: JobErrorKind::ArchivePassword,
    failed_step: Some(LATER_STEP),
});

pub fn post_processing(step: StepIndex) -> State {
    State::PostProcessing { step }
}

pub fn paused(reason: PauseReason, resume_step: Option<StepIndex>) -> State {
    State::Paused { reason, resume_step }
}

/// One representative of every state, with every pause reason, paused both
/// before and during post-processing.
pub fn all_states() -> Vec<State> {
    let mut states = vec![
        State::Queued,
        State::Starting,
        State::Resolving,
        State::Active,
        State::Waiting,
        State::Verifying,
        post_processing(StepIndex::FIRST),
        post_processing(LATER_STEP),
        State::Complete,
        TRANSFER_FAILURE,
        STEP_FAILURE,
    ];
    for reason in REASONS {
        states.push(paused(reason, None));
        states.push(paused(reason, Some(LATER_STEP)));
    }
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
        Event::StepSucceeded { next: LATER_STEP },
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
