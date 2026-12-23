//! Invariants that hold across arbitrary sequences of events.

mod support;

use bw_core::job::{Effect, Event, State, transition};
use proptest::prelude::*;
use proptest::sample::select;
use support::{LATER_STEP, REASONS, all_events, all_states};

/// Events that move a job toward `Complete`.
const FORWARD: [Event; 9] = [
    Event::SlotGranted,
    Event::ResolverNeeded,
    Event::Resolved,
    Event::ProbeSucceeded,
    Event::WaitEnded,
    Event::BytesComplete,
    Event::Verified,
    Event::StepSucceeded { next: LATER_STEP },
    Event::StepsSucceeded,
];

/// Weighted toward forward progress so that walks regularly reach `Complete`.
fn event_sequences() -> impl Strategy<Value = Vec<Event>> {
    let event = prop_oneof![3 => select(FORWARD.to_vec()), 1 => select(all_events())];
    proptest::collection::vec(event, 0..64)
}

struct Step<'a> {
    from: State,
    to: State,
    effects: &'a [Effect],
}

/// Whether the bytes on disk are verified after `step`, mirroring G3.
fn verified_after(step: &Step<'_>, is_verified: bool) -> bool {
    let is_new_bytes = step.to == State::Active || step.effects.contains(&Effect::ResetProgress);
    let is_newly_verified = step.from == State::Verifying && matches!(step.to, State::PostProcessing { .. });
    (is_verified || is_newly_verified) && !is_new_bytes
}

proptest! {
    #[test]
    fn a_job_completes_only_with_verified_bytes(events in event_sequences()) {
        let mut state = State::Queued;
        let mut is_verified = false;
        for event in events {
            let Ok((next, effects)) = transition(state, event) else { continue };
            let step = Step { from: state, to: next, effects: &effects };
            is_verified = verified_after(&step, is_verified);
            if next == State::Complete {
                prop_assert!(is_verified, "reached Complete from {state:?} without verification");
            }
            state = next;
        }
    }

    #[test]
    fn leaving_active_early_always_checkpoints(events in event_sequences()) {
        let mut state = State::Queued;
        for event in events {
            let Ok((next, effects)) = transition(state, event) else { continue };
            let is_early_exit = state == State::Active && next != State::Verifying && next != state;
            if is_early_exit {
                prop_assert!(effects.contains(&Effect::Checkpoint), "{state:?} -> {next:?}: {effects:?}");
            }
            state = next;
        }
    }

    #[test]
    fn rejected_events_name_the_state_and_event(
        state in select(all_states()),
        event in select(all_events()),
    ) {
        if let Err(error) = transition(state, event) {
            prop_assert_eq!((error.state, error.event), (state, event));
        }
    }

    #[test]
    fn complete_jobs_accept_no_event(event in select(all_events())) {
        prop_assert!(transition(State::Complete, event).is_err());
    }

    #[test]
    fn every_non_terminal_job_can_pause(
        state in select(all_states()),
        reason in select(REASONS.to_vec()),
    ) {
        prop_assume!(!state.is_terminal());

        let (next, _) = transition(state, Event::Pause(reason)).expect("pause accepted");

        let is_paused = matches!(next, State::Paused { .. });
        prop_assert!(is_paused);
    }
}
