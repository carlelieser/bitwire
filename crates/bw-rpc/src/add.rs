//! `job.add`: one job per input, with the shared options and each entry's
//! own, all added or none.

use std::path::PathBuf;

use bw_app::{AddJob, Engine, NewJob, check_connections};
use bw_core::api::add::{AddEntry, AddInput, AddOptions, AddParams, AddResult};
use bw_core::api::request::OptionsChange;
use bw_core::api::{ErrorKind, RpcError};
use bw_core::checksum::Checksum;
use bw_core::locator::Locator;
use bw_core::request::RequestContext;
use bw_core::request_rules::{self, RequestField, RequestRefusal};
use serde_json::Value;

use crate::errors::{app_error, invalid_params};
use crate::jobs::{OPTIONS, job_view, locator, published_checksum, user_checksum};
use crate::queues::queue_id;
use crate::request::{refused, request_change, request_context};
use crate::{Outcome, parse, reply};

/// Checks every input before adding any, so one bad input adds nothing.
pub async fn add(engine: &Engine, params: Value) -> Outcome {
    let params: AddParams = parse(params)?;
    if params.inputs.is_empty() {
        return Err(invalid_params("inputs must not be empty"));
    }
    let shared = Shared::new(&params.options).map_err(|refusal| refused(refusal.within(OPTIONS)))?;
    let directory = directory(&params.options)?;
    let queue = params.options.queue.as_deref().map(queue_id).transpose()?;
    let inputs = params
        .inputs
        .iter()
        .enumerate()
        .map(|(index, input)| link(index, input))
        .collect::<Result<Vec<_>, _>>()?;
    let takes = |index: usize, field| takes_shared(&params.inputs[index], field);
    request_rules::check_one_origin(&shared.context, &inputs, takes)
        .map_err(|refusal| refused(refusal.within(OPTIONS)))?;
    let mut adds = Vec::with_capacity(inputs.len());
    for (index, (input, locator)) in params.inputs.iter().zip(inputs).enumerate() {
        let job = AddJob {
            input: locator,
            directory: directory.clone(),
            queue,
        };
        adds.push(new_job(job, input, &shared).map_err(|error| error.within_entry(index))?);
    }
    let added = engine
        .add_all(adds, params.on_duplicate)
        .await
        .map_err(app_error)?;
    reply(&AddResult {
        jobs: added.jobs.iter().map(|job| job_view(engine, job)).collect(),
        skipped: added.skipped.iter().map(|job| job_view(engine, job)).collect(),
        request_options_not_applied: added
            .unapplied_contexts
            .iter()
            .map(|&index| wire_index(index))
            .collect(),
    })
}

/// The entry's input, refused at its own path when the login it holds could
/// not be sent; the engine moves that login into the credentials.
fn link(index: usize, input: &AddInput) -> Result<Locator, RpcError> {
    let link = locator(input.input())?;
    if let Err(refusal) = request_rules::take_login(link.clone()) {
        let path = match input {
            AddInput::Input(_) => format!("inputs[{index}]"),
            AddInput::Entry(_) => format!("inputs[{index}].input"),
        };
        return Err(refused(refusal.at(&path)));
    }
    Ok(link)
}

/// The call's folder, which must be absolute.
fn directory(options: &AddOptions) -> Result<Option<PathBuf>, RpcError> {
    let directory = options.directory.as_deref().map(PathBuf::from);
    if directory.as_deref().is_some_and(|folder| !folder.is_absolute()) {
        return Err(RpcError::new(
            ErrorKind::InvalidInput,
            "directory must be an absolute path",
        ));
    }
    Ok(directory)
}

/// The checksum the user gave and the one `job.probe` found published.
fn entry_checksums(entry: &AddEntry) -> Result<Vec<Checksum>, RpcError> {
    let user = entry.checksum.as_deref().map(user_checksum).transpose()?;
    let published = entry
        .published_checksum
        .as_deref()
        .map(published_checksum)
        .transpose()?;
    Ok(user.into_iter().chain(published).collect())
}

fn wire_index(index: usize) -> u32 {
    u32::try_from(index).unwrap_or(u32::MAX)
}

/// What every job of one `job.add` takes from its shared options, unless
/// its entry gives its own.
struct Shared {
    context: RequestContext,
    max_connections: Option<u16>,
}

impl Shared {
    fn new(options: &AddOptions) -> Result<Self, RequestRefusal> {
        let context = request_context(&options.request())?;
        request_rules::check(&context)?;
        check_connections(options.max_connections)?;
        Ok(Self {
            context,
            max_connections: options.max_connections,
        })
    }
}

/// Why one entry was refused.
enum EntryError {
    /// One of its own options, by its path from the entry's options.
    Option(RequestRefusal),
    Other(RpcError),
}

impl EntryError {
    fn within_entry(self, index: usize) -> RpcError {
        match self {
            Self::Option(refusal) => refused(refusal.within(&format!("inputs[{index}].options"))),
            Self::Other(error) => error,
        }
    }
}

/// `job`, with the name, checksum, and options `input` gives it, and the
/// shared options it does not replace.
fn new_job(job: AddJob, input: &AddInput, shared: &Shared) -> Result<NewJob, EntryError> {
    let (context, max_connections) = match input.own_options() {
        Some(options) => own_options(options, shared).map_err(EntryError::Option)?,
        None => (shared.context.clone(), shared.max_connections),
    };
    if let Err(refusal) = request_rules::check_sent_to(&context, &job.input) {
        if takes_shared(input, RequestField::Credentials) {
            return Err(EntryError::Other(refused(refusal.within(OPTIONS))));
        }
        return Err(EntryError::Option(refusal));
    }
    let (name, checksums) = match input {
        AddInput::Input(_) => (None, Vec::new()),
        AddInput::Entry(entry) => (
            entry.name.clone(),
            entry_checksums(entry).map_err(EntryError::Other)?,
        ),
    };
    Ok(NewJob {
        job,
        name,
        checksums,
        context,
        max_connections,
    })
}

/// The shared options with an entry's own in place of those of the same
/// name, each checked as the shared ones are.
fn own_options(
    options: &OptionsChange,
    shared: &Shared,
) -> Result<(RequestContext, Option<u16>), RequestRefusal> {
    let change = request_change(options)?;
    change.check()?;
    check_connections(options.max_connections.flatten())?;
    let mut context = shared.context.clone();
    change.apply(&mut context);
    request_rules::check(&context)?;
    let max_connections = options.max_connections.unwrap_or(shared.max_connections);
    Ok((context, max_connections))
}

/// Whether `input` takes the shared `field` rather than its own.
fn takes_shared(input: &AddInput, field: RequestField) -> bool {
    let Some(own) = input.own_options() else {
        return true;
    };
    match field {
        RequestField::Cookies => own.cookies.is_none(),
        RequestField::Headers => own.headers.is_none(),
        RequestField::UserAgent => own.user_agent.is_none(),
        RequestField::Referrer => own.referrer.is_none(),
        RequestField::MaxConnections => own.max_connections.is_none(),
        RequestField::Credentials => own.credentials.is_none(),
    }
}
