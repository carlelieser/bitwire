//! A filter's states as a condition: on their names, or on their ranks
//! for a page walked in state order.

use bw_core::job::JobState;
use bw_core::ports::JobMatch;
use rusqlite::types::Value;

use super::Conditions;

/// The column a filter's states are tested on: a page walked in state
/// order tests their ranks on `state_rank`, so it reads only their part of
/// the rank index; any other read tests their names, as written.
pub enum StateColumn {
    Rank,
    Name(String),
}

impl StateColumn {
    fn sql(&self) -> &str {
        match self {
            Self::Rank => "state_rank",
            Self::Name(column) => column,
        }
    }

    fn value(&self, state: JobState) -> Value {
        match self {
            Self::Rank => Value::Integer(i64::from(state.rank())),
            Self::Name(_) => Value::from(state.name().to_owned()),
        }
    }
}

/// One parameter a state, so a single state is an equality the state
/// index reads in id order.
pub fn add_states(conditions: &mut Conditions, filter: &JobMatch, column: &StateColumn) {
    let marks = vec!["?"; filter.states.len()].join(", ");
    let values = filter.states.iter().map(|&state| column.value(state)).collect();
    conditions.push((format!("{} IN ({marks})", column.sql()), values));
}
