//! `job.checkDuplicates`: which inputs an add would treat as duplicates.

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
    let links = params
        .inputs
        .iter()
        .enumerate()
        .map(|(index, input)| link(engine, index, input))
        .collect::<Result<Vec<_>, _>>()?;
    let found = engine.duplicates_of(links).await.map_err(app_error)?;
    reply(&CheckDuplicatesResult {
        duplicates: found.iter().map(row).collect(),
    })
}

/// The input as `job.add` refuses it: one no protocol takes, or whose
/// login could not be sent, at its place in the params.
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
            state: job.state.into(),
        },
        Duplicate::Repeat(of) => DuplicateRow::Repeat {
            of: u32::try_from(*of).unwrap_or(u32::MAX),
        },
    }
}
