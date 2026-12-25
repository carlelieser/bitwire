//! Every state × event pair checked against the transition table in ARCHITECTURE §5.1.

use std::collections::HashMap;

use crate::support::{
    LATER_STEP, REASONS, SCOPES, STEP_FAILURE, TRANSFER_FAILURE, all_events, all_states, paused,
    post_processing,
};
use bw_core::job::{
    Effect, Event, Failure, JobErrorKind, PauseReason, ResumeScope, State, StepIndex, removal_effects,
    transition,
};

type Row = (State, Event, State);

/// Resume scopes narrower than `job.resume`, and the one reason each resumes.
const NARROW_SCOPES: [(ResumeScope, PauseReason); 3] = [
    (ResumeScope::All, PauseReason::All),
    (ResumeScope::Queue, PauseReason::Queue),
    (ResumeScope::Answer, PauseReason::InputRequired),
];

fn transfer_rows() -> Vec<Row> {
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
        (State::Starting, Event::BytesComplete, State::Verifying),
    ]
}

fn verification_rows() -> Vec<Row> {
    let mismatch = State::Failed(Failure {
        kind: JobErrorKind::ChecksumMismatch,
        failed_step: None,
    });
    let first_mismatch = Event::DigestMismatch { has_restarted: false };
    let second_mismatch = Event::DigestMismatch { has_restarted: true };
    vec![
        (
            State::Verifying,
            Event::Verified,
            post_processing(StepIndex::FIRST),
        ),
        (State::Verifying, first_mismatch, State::Starting),
        (State::Verifying, second_mismatch, mismatch),
    ]
}

fn failure_rows() -> Vec<Row> {
    vec![
        (TRANSFER_FAILURE, Event::Retry, State::Queued),
        (TRANSFER_FAILURE, Event::RefreshSource, State::Queued),
        (STEP_FAILURE, Event::Retry, post_processing(LATER_STEP)),
        (STEP_FAILURE, Event::RefreshSource, State::Queued),
    ]
}

fn post_processing_rows() -> Vec<Row> {
    let failed_step = Event::StepFailed {
        step: LATER_STEP,
        kind: JobErrorKind::ArchivePassword,
    };
    let next_step = Event::StepSucceeded { next: LATER_STEP };
    let mut rows = vec![(
        post_processing(StepIndex::FIRST),
        next_step,
        post_processing(LATER_STEP),
    )];
    for step in [StepIndex::FIRST, LATER_STEP] {
        rows.push((post_processing(step), Event::StepsSucceeded, State::Complete));
        rows.push((post_processing(step), failed_step, STEP_FAILURE));
    }
    rows
}

fn paused_by(state: State, reason: PauseReason) -> State {
    match state {
        State::Paused {
            reason: PauseReason::User,
            ..
        } => state,
        State::Paused { resume_step, .. } if reason == PauseReason::User => paused(reason, resume_step),
        State::Paused { .. } => state,
        State::PostProcessing { step } => paused(reason, Some(step)),
        _ => paused(reason, None),
    }
}

fn pause_and_fail_rows() -> Vec<Row> {
    let mut rows = Vec::new();
    for state in all_states().into_iter().filter(|state| !state.is_terminal()) {
        rows.push((state, Event::Fatal(JobErrorKind::Network), TRANSFER_FAILURE));
        for reason in REASONS {
            rows.push((state, Event::Pause(reason), paused_by(state, reason)));
        }
    }
    rows
}

fn resume_rows() -> Vec<Row> {
    let mut rows = Vec::new();
    for state in all_states() {
        let State::Paused { reason, resume_step } = state else {
            continue;
        };
        let resumed = resume_step.map_or(State::Queued, post_processing);
        for scope in SCOPES {
            let is_covered = scope == ResumeScope::Job || NARROW_SCOPES.contains(&(scope, reason));
            if is_covered {
                rows.push((state, Event::Resume(scope), resumed));
            }
        }
    }
    rows
}

fn spec_rows() -> HashMap<(State, Event), State> {
    let rows = [
        transfer_rows(),
        verification_rows(),
        failure_rows(),
        post_processing_rows(),
        pause_and_fail_rows(),
        resume_rows(),
    ]
    .concat();
    let table: HashMap<_, _> = rows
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
    let run_later_step = Effect::RunStep { step: LATER_STEP };
    assert_eq!(effects_of(STEP_FAILURE, Event::Retry), [run_later_step]);
}

#[test]
fn each_succeeded_step_runs_the_next() {
    let effects = effects_of(
        post_processing(StepIndex::FIRST),
        Event::StepSucceeded { next: LATER_STEP },
    );

    assert_eq!(effects, [Effect::RunStep { step: LATER_STEP }]);
}

#[test]
fn answering_a_job_paused_in_post_processing_reruns_the_paused_step() {
    let waiting = paused(PauseReason::InputRequired, Some(LATER_STEP));

    let result = transition(waiting, Event::Resume(ResumeScope::Answer));

    let expected = (
        post_processing(LATER_STEP),
        vec![Effect::RunStep { step: LATER_STEP }],
    );
    assert_eq!(result, Ok(expected));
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
fn pausing_a_job_the_user_paused_keeps_its_reason_without_effects() {
    let user_paused = paused(PauseReason::User, None);

    for reason in REASONS {
        let result = transition(user_paused, Event::Pause(reason));

        assert_eq!(result, Ok((user_paused, Vec::new())), "{reason:?}");
    }
}

#[test]
fn a_pause_by_the_user_replaces_any_other_reason_without_effects() {
    for reason in REASONS.into_iter().filter(|reason| *reason != PauseReason::User) {
        for resume_step in [None, Some(LATER_STEP)] {
            let held = paused(reason, resume_step);

            let result = transition(held, Event::Pause(PauseReason::User));

            let user_paused = paused(PauseReason::User, resume_step);
            assert_eq!(result, Ok((user_paused, Vec::new())), "{reason:?}");
        }
    }
}

#[test]
fn a_pause_by_another_reason_keeps_any_other_reason() {
    for held in REASONS.into_iter().filter(|reason| *reason != PauseReason::User) {
        for reason in REASONS.into_iter().filter(|reason| *reason != PauseReason::User) {
            let state = paused(held, None);

            let result = transition(state, Event::Pause(reason));

            assert_eq!(result, Ok((state, Vec::new())), "{held:?} then {reason:?}");
        }
    }
}

#[test]
fn removing_an_active_job_stops_and_checkpoints_it() {
    assert_eq!(
        removal_effects(State::Active),
        [Effect::StopTransfer, Effect::Checkpoint]
    );
    assert_eq!(removal_effects(State::Complete), []);
}
