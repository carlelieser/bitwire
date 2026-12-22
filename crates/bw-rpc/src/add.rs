//! `job.add`: one job per input with the shared options, all added or
//! none.

use std::path::PathBuf;

use bw_app::{AddJob, AppError, Engine, NewJob};
use bw_core::api::add::{AddInput, AddParams, AddResult};
use bw_core::api::{ErrorKind, RpcError};
use bw_core::request::RequestContext;
use serde_json::Value;

use crate::jobs::{OPTIONS, invalid_params, job_view, locator, user_checksum};
use crate::queues::queue_id;
use crate::request::{app_error_within, request_context};
use crate::{Outcome, parse, reply};

/// Checks every input before adding any, so one bad input adds nothing.
pub async fn add(engine: &Engine, params: Value) -> Outcome {
    let params: AddParams = parse(params)?;
    if params.inputs.is_empty() {
        return Err(invalid_params("inputs must not be empty"));
    }
    let shared = Shared {
        context: request_context(&params.options.request())
            .map_err(|refusal| app_error_within(OPTIONS, AppError::RequestOption(refusal)))?,
        max_connections: params.options.max_connections,
    };
    let directory = params.options.directory.map(PathBuf::from);
    if directory.as_deref().is_some_and(|folder| !folder.is_absolute()) {
        return Err(RpcError::new(
            ErrorKind::InvalidInput,
            "directory must be an absolute path",
        ));
    }
    let queue = params.options.queue.as_deref().map(queue_id).transpose()?;
    let adds = params
        .inputs
        .iter()
        .map(|input| {
            let job = AddJob {
                input: locator(input.input())?,
                directory: directory.clone(),
                queue,
            };
            new_job(job, input, &shared)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let added = engine
        .add_all(adds, params.on_duplicate)
        .await
        .map_err(|error| app_error_within(OPTIONS, error))?;
    reply(&AddResult {
        jobs: added.jobs.iter().map(|job| job_view(engine, job)).collect(),
        skipped: added.skipped.iter().map(|job| job_view(engine, job)).collect(),
        request_options_not_applied: added.has_unapplied_context,
    })
}

/// What every job of one `job.add` takes from its shared options.
struct Shared {
    context: RequestContext,
    max_connections: Option<u16>,
}

/// `job`, with the name and checksum `input` gives it and the shared options.
fn new_job(job: AddJob, input: &AddInput, shared: &Shared) -> Result<NewJob, RpcError> {
    let (name, checksum) = match input {
        AddInput::Input(_) => (None, None),
        AddInput::Entry(entry) => (
            entry.name.clone(),
            entry.checksum.as_deref().map(user_checksum).transpose()?,
        ),
    };
    Ok(NewJob {
        job,
        name,
        checksum,
        context: shared.context.clone(),
        max_connections: shared.max_connections,
    })
}

