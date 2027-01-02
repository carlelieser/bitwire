use bw_core::api::add::{AddResult, NotAdded, Repeat, SameAdd};
use serde_json::Value;

use super::send::Answered;
use crate::exit;
use crate::failure::Failure;

pub fn decoded(answer: &Value) -> Result<AddResult, Failure> {
    serde_json::from_value(answer.clone())
        .map_err(|error| Failure::new(exit::FAILURE, format!("bad reply from engine: {error}")))
}

/// Indices count over the links of every call.
pub fn document(answers: &[Answered]) -> Result<String, Failure> {
    match answers {
        [] => Ok(String::new()),
        [only] => Ok(only.answer.to_string()),
        several => {
            let results = several
                .iter()
                .map(|answered| decoded(&answered.answer).map(|result| (result, answered.offset)))
                .collect::<Result<Vec<_>, _>>()?;
            serde_json::to_string(&added_up(results)).map_err(|error| {
                Failure::new(exit::FAILURE, format!("Bitwire can't write its output: {error}"))
            })
        }
    }
}

fn added_up(results: Vec<(AddResult, usize)>) -> AddResult {
    let mut all = AddResult {
        jobs: Vec::new(),
        added_count: 0,
        ids: Vec::new(),
        skipped: Vec::new(),
        skipped_count: 0,
        skipped_ids: Vec::new(),
        request_options_not_applied: Vec::new(),
        not_added: Vec::new(),
        same_add: Vec::new(),
        repeats: Vec::new(),
    };
    for (result, offset) in results {
        let shift = |index: u32| index.saturating_add(u32::try_from(offset).unwrap_or(u32::MAX));
        all.jobs.extend(result.jobs);
        all.added_count += result.added_count;
        all.ids.extend(result.ids);
        all.skipped.extend(result.skipped);
        all.skipped_count += result.skipped_count;
        all.skipped_ids.extend(result.skipped_ids);
        all.request_options_not_applied
            .extend(result.request_options_not_applied.into_iter().map(shift));
        all.not_added
            .extend(result.not_added.into_iter().map(|not| NotAdded {
                index: shift(not.index),
                ..not
            }));
        all.same_add
            .extend(result.same_add.into_iter().map(|same| SameAdd {
                index: shift(same.index),
                ..same
            }));
        all.repeats
            .extend(result.repeats.into_iter().map(|repeat| Repeat {
                index: shift(repeat.index),
                of: shift(repeat.of),
            }));
    }
    all
}
