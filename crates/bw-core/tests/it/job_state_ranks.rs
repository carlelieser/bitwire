//! The state ranks index per-state counts, so they are exactly
//! `0..JobState::COUNT`, one state each.

use std::collections::HashSet;

use bw_core::job::JobState;

#[test]
fn the_state_ranks_are_exactly_zero_to_count() {
    let count = u8::try_from(JobState::COUNT).expect("few states");
    let states: Vec<JobState> = (0..count).filter_map(JobState::from_rank).collect();
    assert_eq!(states.len(), JobState::COUNT, "a rank below COUNT has no state");
    let ranks: Vec<u8> = states.iter().map(|state| state.rank()).collect();
    assert_eq!(ranks, (0..count).collect::<Vec<u8>>());
    assert_eq!(states.iter().collect::<HashSet<_>>().len(), JobState::COUNT);
    assert_eq!(JobState::from_rank(count), None, "a state ranks past COUNT");
}
