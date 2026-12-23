//! The sidebar's groups of states (FEATURES §5 "Sidebar") in
//! `api/sidebar-groups.json`, which the UI's tests run too: each engine
//! state is in one group, and the file names no other.

use bw_core::job::JobState;
use serde::Deserialize;

const GROUPS: &str = include_str!("../../../../api/sidebar-groups.json");

#[derive(Deserialize)]
struct Group {
    group: String,
    states: Vec<JobState>,
}

/// Fails to compile when an engine state is added, until this lists it.
fn every_state() -> Vec<JobState> {
    let all = vec![
        JobState::Queued,
        JobState::Starting,
        JobState::Resolving,
        JobState::Active,
        JobState::Waiting,
        JobState::Verifying,
        JobState::PostProcessing,
        JobState::Complete,
        JobState::Failed,
        JobState::Paused,
    ];
    for state in &all {
        match state {
            JobState::Queued
            | JobState::Starting
            | JobState::Resolving
            | JobState::Active
            | JobState::Waiting
            | JobState::Verifying
            | JobState::PostProcessing
            | JobState::Complete
            | JobState::Failed
            | JobState::Paused => {}
        }
    }
    all
}

#[test]
fn every_engine_state_is_in_exactly_one_group() {
    let groups: Vec<Group> = serde_json::from_str(GROUPS).expect("groups");

    let mut listed: Vec<JobState> = groups.iter().flat_map(|group| group.states.clone()).collect();
    let mut expected = every_state();
    listed.sort_by_key(|state| state.rank());
    expected.sort_by_key(|state| state.rank());

    assert_eq!(
        listed,
        expected,
        "each state once, in {:?}",
        groups.iter().map(|group| &group.group).collect::<Vec<_>>()
    );
}
