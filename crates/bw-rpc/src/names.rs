//! `job.previewNames`: what `job.add` would do to each row's name.

use bw_app::{AddJob, AppError, Engine, NewJob, PreviewRow, RowAnswer};
use bw_core::api::names::{
    MAX_PREVIEW_ROWS, NamePreview, PreviewInput, PreviewNamesParams, PreviewNamesResult, RowPreview,
};
use bw_core::api::{ErrorData, ErrorKind, RpcError};
use bw_core::path::ConflictPolicy;
use bw_core::request_rules::{RequestField, RequestRefusal};
use bw_core::text_bounds::{self, JobText};
use serde_json::Value;

use crate::add::{OVERWRITE_NEEDS_NAME, check_categories, directory, supported};
use crate::errors::{app_error, invalid_params, too_long};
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
    if let Some(refusal) = folder_too_long(params.options.directory.as_deref()) {
        return reply(&every_row_refused(&params, refusal));
    }
    let rows = rows(engine, &params)?;
    let answers = engine.preview_names(rows).await.map_err(app_error)?;
    let names = answers.into_iter().enumerate().map(row_preview).collect();
    reply(&PreviewNamesResult { names })
}

/// The rows the engine previews, each refused at its place in the params
/// as `job.add` refuses it before the engine sees it.
fn rows(engine: &Engine, params: &PreviewNamesParams) -> Result<Vec<PreviewRow>, RpcError> {
    let directory = directory(params.options.directory.as_deref())?;
    let queue = params.options.queue.as_deref().map(queue_id).transpose()?;
    let mut rows = Vec::with_capacity(params.inputs.len());
    for (index, input) in params.inputs.iter().enumerate() {
        let conflict = input.conflict.or(params.options.conflict);
        check_overwrite(input, conflict, index)?;
        let path = format!("inputs[{index}].input");
        let link = locator_at(engine, &input.input, &path)?;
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
    Ok(rows)
}

/// The wire answer for the row at `index`: its name, or the refusal the
/// add would give it, at the row's place in the add's params.
fn row_preview((index, answer): (usize, RowAnswer)) -> RowPreview {
    match answer.name {
        Ok(name) => RowPreview {
            folder_kept: answer.folder_kept,
            ..RowPreview::from(name)
        },
        Err(error) => RowPreview {
            error: Some(row_refused(error, index)),
            ..RowPreview::from(NamePreview::Refused)
        },
    }
}

/// The refusal `job.add` gives a shared folder longer than a job's may be,
/// at the folder's place in the options.
fn folder_too_long(folder: Option<&str>) -> Option<RpcError> {
    let refusal = text_bounds::check(JobText::Directory, folder?).err()?;
    Some(too_long(refusal, &format!("{OPTIONS}.directory")))
}

/// Every row answered with the refusal the add would give them all.
fn every_row_refused(params: &PreviewNamesParams, refusal: RpcError) -> PreviewNamesResult {
    let refused = || RowPreview {
        error: Some(refusal.clone()),
        ..RowPreview::from(NamePreview::Refused)
    };
    PreviewNamesResult {
        names: params.inputs.iter().map(|_| refused()).collect(),
    }
}

/// The refusal `job.add` gives the row at `index` for `error`.
fn row_refused(error: AppError, index: usize) -> RpcError {
    match error {
        AppError::PathTooLong { refusal, .. } => too_long(refusal, &format!("inputs[{index}]")),
        other => app_error(other),
    }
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
