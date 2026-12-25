use std::fmt;

use super::{Effect, Event, Failure, JobErrorKind, PauseReason, ResumeScope, State, StepIndex};

/// An event that the job's current state does not accept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TransitionError {
    pub state: State,
    pub event: Event,
}

impl fmt::Display for TransitionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "cannot apply {:?} to a job in {:?}",
            self.event, self.state
        )
    }
}

impl std::error::Error for TransitionError {}

/// Applies `event` to a job in `state`, returning the next state and the
/// effects to carry out. Pausing an already paused job has no effects: a pause
/// by the user replaces any other reason, and no other reason replaces the
/// user's; resuming a job paused during post-processing continues at
/// the paused step.
pub fn transition(state: State, event: Event) -> Result<(State, Vec<Effect>), TransitionError> {
    let next = next_state(state, event).ok_or(TransitionError { state, event })?;
    Ok((next, effects(state, event, next)))
}

/// Effects of removing a job in `state` with `job.remove`; its row is deleted afterwards.
pub fn removal_effects(state: State) -> Vec<Effect> {
    interruption_effects(state)
}

fn next_state(state: State, event: Event) -> Option<State> {
    match event {
        Event::Pause(reason) => pause(state, reason),
        Event::Resume(scope) => resume(state, scope),
        Event::Fatal(kind) => fail(state, kind),
        Event::Retry => retry(state),
        Event::RefreshSource => refresh_source(state),
        _ => advance(state, event),
    }
}

fn pause(state: State, reason: PauseReason) -> Option<State> {
    match state {
        State::Paused { resume_step, .. } if reason == PauseReason::User => {
            Some(State::Paused { reason, resume_step })
        }
        State::Paused { .. } => Some(state),
        _ if state.is_terminal() => None,
        State::PostProcessing { step } => Some(State::Paused {
            reason,
            resume_step: Some(step),
        }),
        _ => Some(State::Paused {
            reason,
            resume_step: None,
        }),
    }
}

fn resume(state: State, scope: ResumeScope) -> Option<State> {
    let State::Paused { reason, resume_step } = state else {
        return None;
    };
    let resumed = resume_step.map_or(State::Queued, |step| State::PostProcessing { step });
    scope.covers(reason).then_some(resumed)
}

fn fail(state: State, kind: JobErrorKind) -> Option<State> {
    let failure = Failure {
        kind,
        failed_step: None,
    };
    (!state.is_terminal()).then_some(State::Failed(failure))
}

fn retry(state: State) -> Option<State> {
    match state {
        State::Failed(Failure {
            failed_step: Some(step),
            ..
        }) => Some(State::PostProcessing { step }),
        State::Failed(_) => Some(State::Queued),
        _ => None,
    }
}

fn refresh_source(state: State) -> Option<State> {
    matches!(state, State::Failed(_)).then_some(State::Queued)
}

fn advance(state: State, event: Event) -> Option<State> {
    match (state, event) {
        (State::Queued, Event::SlotGranted) => Some(State::Starting),
        (State::Starting, Event::ResolverNeeded) => Some(State::Resolving),
        (State::Resolving, Event::Resolved) => Some(State::Starting),
        (State::Starting, Event::ProbeSucceeded) => Some(State::Active),
        (State::Starting | State::Resolving | State::Active, Event::Stalled) => Some(State::Waiting),
        (State::Waiting, Event::WaitEnded) => Some(State::Starting),
        (State::Starting | State::Active, Event::BytesComplete) => Some(State::Verifying),
        (State::Verifying, event) => after_verification(event),
        (State::PostProcessing { step }, event) => after_post_processing(step, event),
        _ => None,
    }
}

fn after_verification(event: Event) -> Option<State> {
    match event {
        Event::Verified => Some(State::PostProcessing {
            step: StepIndex::FIRST,
        }),
        Event::DigestMismatch { has_restarted: false } => Some(State::Starting),
        Event::DigestMismatch { has_restarted: true } => Some(State::Failed(Failure {
            kind: JobErrorKind::ChecksumMismatch,
            failed_step: None,
        })),
        _ => None,
    }
}

fn after_post_processing(current: StepIndex, event: Event) -> Option<State> {
    match event {
        Event::StepSucceeded { next } if next > current => Some(State::PostProcessing { step: next }),
        Event::StepsSucceeded => Some(State::Complete),
        Event::StepFailed { step, kind } => Some(State::Failed(Failure {
            kind,
            failed_step: Some(step),
        })),
        _ => None,
    }
}

fn effects(from: State, event: Event, to: State) -> Vec<Effect> {
    if from == to {
        return Vec::new();
    }
    let mut effects = exit_effects(from, event, to);
    effects.extend(entry_effects(to));
    effects
}

fn exit_effects(from: State, event: Event, to: State) -> Vec<Effect> {
    match (from, to) {
        (State::Active, State::Verifying) => vec![Effect::Checkpoint],
        (State::Verifying, State::Starting) => vec![Effect::ResetProgress],
        _ if event.is_interruption() => interruption_effects(from),
        _ => Vec::new(),
    }
}

fn interruption_effects(state: State) -> Vec<Effect> {
    match state {
        State::Active => vec![Effect::StopTransfer, Effect::Checkpoint],
        State::Starting | State::Resolving | State::Verifying | State::PostProcessing { .. } => {
            vec![Effect::CancelWork]
        }
        State::Waiting => vec![Effect::CancelRetry],
        State::Queued | State::Complete | State::Failed(_) | State::Paused { .. } => Vec::new(),
    }
}

fn entry_effects(state: State) -> Vec<Effect> {
    match state {
        State::Starting => vec![Effect::ProbeSources],
        State::Resolving => vec![Effect::RunResolvers],
        State::Active => vec![Effect::StartTransfer],
        State::Waiting => vec![Effect::ScheduleRetry],
        State::Verifying => vec![Effect::VerifyAndFinalize],
        State::PostProcessing { step } => vec![Effect::RunStep { step }],
        State::Queued | State::Complete | State::Failed(_) | State::Paused { .. } => Vec::new(),
    }
}
