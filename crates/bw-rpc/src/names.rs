//! `job.previewNames`: what `job.add` would do to each row's name.

use bw_app::{AddJob, Engine, NewJob, PreviewRow};
use bw_core::api::names::{MAX_PREVIEW_ROWS, PreviewInput, PreviewNamesParams, PreviewNamesResult};
use bw_core::api::{ErrorData, ErrorKind, RpcError};
use bw_core::path::ConflictPolicy;
use bw_core::request_rules::{RequestField, RequestRefusal};
use serde_json::Value;

use crate::add::{OVERWRITE_NEEDS_NAME, check_categories, directory, supported};
use crate::errors::{app_error, invalid_params};
use crate::jobs::{OPTIONS, locator_at};
use crate::queues::queue_id;
use crate::request::refused;
use crate::{Outcome, parse, reply};

pub async fn preview(engine: &Engine, params: Value) -> Outcome {
    let params: PreviewNamesParams = parse(params)?;
    if params.inputs.is_empty() {
        return Err(invalid_params("inputs must not be empty"));
    }
    if params.inputs.len() > MAX_PREVIEW_ROWS {
        return Err(too_many_rows(MAX_PREVIEW_ROWS));
    }
    let own = params.inputs.iter().map(|input| input.category.as_ref());
    check_categories(engine, params.options.category.as_ref(), own)?;
    let directory = directory(params.options.directory.as_deref())?;
    let queue = params.options.queue.as_deref().map(queue_id).transpose()?;
    let mut rows = Vec::with_capacity(params.inputs.len());
    for (index, input) in params.inputs.iter().enumerate() {
        let conflict = input.conflict.or(params.options.conflict);
        check_overwrite(input, conflict, index)?;
        let path = format!("inputs[{index}].input");
        let link = locator_at(&input.input, &path)?;
        supported(engine, &link, &path)?;
        rows.push(PreviewRow {
            job: NewJob {
                name: input.name.clone(),
                conflict,
                category: input.category.clone().or_else(|| params.options.category.clone()),
                ..NewJob::from(AddJob {
                    input: link,
                    directory: directory.clone(),
                    queue,
                })
            },
            suggested_name: input.suggested_name.clone(),
            media_type: input.mime.clone(),
        });
    }
    let names = engine.preview_names(rows).await.map_err(app_error)?;
    reply(&PreviewNamesResult { names })
}

/// Refuses `overwrite` for a row without its own name, as `job.add` does,
/// at the path where the `overwrite` is.
fn check_overwrite(
    input: &PreviewInput,
    conflict: Option<ConflictPolicy>,
    index: usize,
) -> Result<(), RpcError> {
    if conflict != Some(ConflictPolicy::Overwrite) || input.name.is_some() {
        return Ok(());
    }
    let refusal = RequestRefusal::new(RequestField::Conflict, OVERWRITE_NEEDS_NAME);
    Err(refused(if input.conflict.is_some() {
        refusal.at(&format!("inputs[{index}].conflict"))
    } else {
        refusal.within(OPTIONS)
    }))
}

/// The refusal of a question with more rows than one call takes.
pub(crate) fn too_many_rows(max: usize) -> RpcError {
    let mut data = ErrorData::of(ErrorKind::InvalidParams);
    data.max_rows = Some(max as u64);
    RpcError::with_data(data, format!("inputs has more than {max} rows"))
}
