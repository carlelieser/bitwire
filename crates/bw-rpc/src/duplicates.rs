use bw_app::{Duplicate, Engine};
use bw_core::api::RpcError;
use bw_core::api::duplicates::{
    CheckDuplicatesParams, CheckDuplicatesResult, DuplicateRow, MAX_DUPLICATE_ROWS,
};
use bw_core::locator::Locator;
use bw_core::request_rules;
use serde_json::Value;

use crate::add::supported;
use crate::errors::{app_error, invalid_params};
use crate::jobs::locator_at;
use crate::names::too_many_rows;
use crate::request::refused;
use crate::{Outcome, parse, reply};

pub async fn check(engine: &Engine, params: Value) -> Outcome {
    let params: CheckDuplicatesParams = parse(params)?;
    if params.inputs.is_empty() {
        return Err(invalid_params("inputs must not be empty"));
    }
    if params.inputs.len() > MAX_DUPLICATE_ROWS {
        return Err(too_many_rows(MAX_DUPLICATE_ROWS));
    }
    let parsed: Vec<_> = params
        .inputs
        .iter()
        .enumerate()
        .map(|(index, input)| link(engine, index, input))
        .collect();
    // A row `job.add` refuses answers `invalid` in its own place, so one bad
    // row does not refuse the rows beside it. An invalid row is not looked
    // up, and a row after it is not a repeat of it.
    let links: Vec<Locator> = parsed
        .iter()
        .filter_map(|parsed| parsed.as_ref().ok().cloned())
        .collect();
    let found = engine.duplicates_of(links).await.map_err(app_error)?;
    let mut found = found.into_iter();
    let duplicates = parsed
        .into_iter()
        .map(|parsed| match parsed {
            Err(error) => DuplicateRow::Invalid { error },
            Ok(_) => match found.next() {
                Some(duplicate) => row(&duplicate),
                None => unreachable!("a parsed row was looked up"),
            },
        })
        .collect();
    reply(&CheckDuplicatesResult { duplicates })
}

/// Refuses what `job.add` refuses, so the check agrees with the add.
fn link(engine: &Engine, index: usize, input: &str) -> Result<Locator, RpcError> {
    let path = format!("inputs[{index}]");
    let link = locator_at(engine, input, &path)?;
    supported(engine, &link, &path)?;
    if let Err(refusal) = request_rules::take_login(link.clone()) {
        return Err(refused(refusal.at(&path)));
    }
    Ok(link)
}

fn row(duplicate: &Duplicate) -> DuplicateRow {
    match duplicate {
        Duplicate::Fresh => DuplicateRow::Fresh,
        Duplicate::Existing(job) => DuplicateRow::Existing {
            job: job.id.to_string(),
            state: job.status.state.into(),
        },
        Duplicate::Repeat(of) => DuplicateRow::Repeat {
            of: u32::try_from(*of).unwrap_or(u32::MAX),
        },
    }
}
