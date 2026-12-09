//! Every state × event pair checked against the transition table in ARCHITECTURE §5.1.

mod support;

use std::collections::HashMap;

use bw_core::job::{
    Effect, Event, Failure, JobErrorKind, PauseReason, ResumeScope, State, StepIndex, removal_effects,
    transition,
};
use support::{LATER_STEP, REASONS, STEP_FAILURE, TRANSFER_FAILURE, all_events, all_states};

type Rows = HashMap<(State, Event), State>;

fn transfer_rows() -> Vec<(State, Event, State)> {
    vec![
        (State::Queued, Event::SlotGranted, State::Starting),
        (State::Starting, Event::ResolverNeeded, State::Resolving),
        (State::Resolving, Event::Resolved, State::Starting),
        (State::Starting, Event::ProbeSucceeded, State::Active),
        (State::Starting, Event::Stalled, State::Waiting),
        (State::Resolving, Event::Stalled, State::Waiting),
        (State::Active, Event::Stalled, State::Waiting),
        (State::Waiting, Event::WaitEnded, State::Starting),
        (State::Active, Event::BytesComplete, State::Verifying),
    ]
}

fn verification_rows() -> Vec<(State, Event, State)> {
    let post_processing = State::PostProcessing {
        from_step: StepIndex::FIRST,
    };
    let mismatch = State::Failed(Failure {
        kind: JobErrorKind::ChecksumMismatch,
        failed_step: None,
    });
    let first_mismatch = Event::DigestMismatch { has_restarted: false };
    let second_mismatch = Event::DigestMismatch { has_restarted: true };
    vec![
        (State::Verifying, Event::Verified, post_processing),
        (State::Verifying, first_mismatch, State::Starting),
        (State::Verifying, second_mismatch, mismatch),
    ]
}

fn failure_rows() -> Vec<(State, Event, State)> {
    let retry_step = State::PostProcessing {
        from_step: LATER_STEP,
    };
    vec![
        (TRANSFER_FAILURE, Event::Retry, State::Queued),
        (TRANSFER_FAILURE, Event::RefreshSource, State::Queued),
        (STEP_FAILURE, Event::Retry, retry_step),
        (STEP_FAILURE, Event::RefreshSource, State::Queued),
    ]
}

fn post_processing_rows() -> Vec<(State, Event, State)> {
    let mut rows = Vec::new();
    for from_step in [StepIndex::FIRST, LATER_STEP] {
        let state = State::PostProcessing { from_step };
        rows.push((state, Event::StepsSucceeded, State::Complete));
        let failed_step = Event::StepFailed {
            step: LATER_STEP,
            kind: JobErrorKind::ArchivePassword,
        };
        rows.push((state, failed_step, STEP_FAILURE));
    }
    rows
}

fn control_rows() -> Vec<(State, Event, State)> {
    let mut rows = Vec::new();
    for state in all_states().into_iter().filter(|state| !state.is_terminal()) {
        rows.push((state, Event::Fatal(JobErrorKind::Network), TRANSFER_FAILURE));
        for reason in REASONS {
            let paused = if matches!(state, State::Paused(_)) {
                state
            } else {
                State::Paused(reason)
            };
            rows.push((state, Event::Pause(reason), paused));
        }
    }
    for reason in REASONS {
        let paused = State::Paused(reason);
        rows.push((paused, Event::Resume(ResumeScope::Job), State::Queued));
    }
    rows.push((
        State::Paused(PauseReason::All),
        Event::Resume(ResumeScope::All),
        State::Queued,
    ));
    rows.push((
        State::Paused(PauseReason::Queue),
        Event::Resume(ResumeScope::Queue),
        State::Queued,
    ));
    rows
}

fn spec_rows() -> Rows {
    let rows: Vec<_> = [
        transfer_rows(),
        verification_rows(),
        failure_rows(),
        post_processing_rows(),
        control_rows(),
    ]
    .concat();
    let table: Rows = rows
        .iter()
        .map(|&(state, event, next)| ((state, event), next))
        .collect();
    assert_eq!(
        table.len(),
        rows.len(),
        "the specification table lists a pair twice"
    );
    table
}

#[test]
fn every_state_and_event_pair_follows_the_specification() {
    let table = spec_rows();
    for state in all_states() {
        for event in all_events() {
            let actual = transition(state, event).map(|(next, _)| next);
            match table.get(&(state, event)) {
                Some(&expected) => assert_eq!(actual, Ok(expected), "{state:?} + {event:?}"),
                None => assert!(
                    actual.is_err(),
                    "{state:?} + {event:?} should be rejected, got {actual:?}"
                ),
            }
        }
    }
}

#[test]
fn rejected_event_reports_state_and_event() {
    let error = transition(State::Complete, Event::Retry).unwrap_err();

    assert_eq!((error.state, error.event), (State::Complete, Event::Retry));
}

fn effects_of(state: State, event: Event) -> Vec<Effect> {
    transition(state, event).expect("allowed transition").1
}

#[test]
fn entering_a_state_starts_its_work() {
    assert_eq!(
        effects_of(State::Queued, Event::SlotGranted),
        [Effect::ProbeSources]
    );
    assert_eq!(
        effects_of(State::Starting, Event::ResolverNeeded),
        [Effect::RunResolvers]
    );
    assert_eq!(
        effects_of(State::Starting, Event::ProbeSucceeded),
        [Effect::StartTransfer]
    );
    let retry_from_step = Effect::RunPostProcessing {
        from_step: LATER_STEP,
    };
    assert_eq!(effects_of(STEP_FAILURE, Event::Retry), [retry_from_step]);
}

#[test]
fn finishing_the_transfer_checkpoints_before_verifying() {
    let effects = effects_of(State::Active, Event::BytesComplete);

    assert_eq!(effects, [Effect::Checkpoint, Effect::VerifyAndFinalize]);
}

#[test]
fn first_digest_mismatch_discards_progress_and_restarts() {
    let effects = effects_of(State::Verifying, Event::DigestMismatch { has_restarted: false });

    assert_eq!(effects, [Effect::ResetProgress, Effect::ProbeSources]);
}

#[test]
fn interruptions_stop_in_flight_work() {
    let pause = Event::Pause(PauseReason::User);
    assert_eq!(
        effects_of(State::Active, pause),
        [Effect::StopTransfer, Effect::Checkpoint]
    );
    assert_eq!(effects_of(State::Verifying, pause), [Effect::CancelWork]);
    assert_eq!(effects_of(State::Waiting, pause), [Effect::CancelRetry]);
    let stalled = effects_of(State::Active, Event::Stalled);
    assert_eq!(
        stalled,
        [Effect::StopTransfer, Effect::Checkpoint, Effect::ScheduleRetry]
    );
}

#[test]
fn pausing_a_paused_job_keeps_its_reason_without_effects() {
    let paused = State::Paused(PauseReason::User);

    let result = transition(paused, Event::Pause(PauseReason::All));

    assert_eq!(result, Ok((paused, Vec::new())));
}

#[test]
fn removing_an_active_job_stops_and_checkpoints_it() {
    assert_eq!(
        removal_effects(State::Active),
        [Effect::StopTransfer, Effect::Checkpoint]
    );
    assert_eq!(removal_effects(State::Complete), []);
}
