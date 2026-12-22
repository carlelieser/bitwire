//! `job.add`: one job per input, with the shared options and each entry's
//! own, all added or none.

use std::path::PathBuf;

use bw_app::{AddJob, Added, Engine, NewJob, check_connections};
use bw_core::api::add::{AddEntry, AddInput, AddOptions, AddParams, AddResult, NotAdded, NotAddedReason};
use bw_core::api::request::OptionsChange;
use bw_core::api::{ErrorKind, RpcError};
use bw_core::checksum::Checksum;
use bw_core::limit_rules::{LimitField, LimitRefusal, check_limit};
use bw_core::locator::Locator;
use bw_core::path::ConflictPolicy;
use bw_core::request::RequestContext;
use bw_core::request_rules::{self, RequestField, RequestRefusal};
use serde_json::Value;

use crate::errors::{app_error, invalid_params};
use crate::jobs::{OPTIONS, job_view, locator, published_checksum, user_checksum};
use crate::queues::queue_id;
use crate::request::{app_error_within, limit_refused, refused, request_change, request_context, within};
use crate::{Outcome, parse, reply};

/// Why `overwrite` was refused, without the input.
pub(crate) const OVERWRITE_NEEDS_NAME: &str =
    "overwrite needs the file's name, so the file it replaces is known";

/// Checks every input before adding any, so one bad input adds nothing.
pub async fn add(engine: &Engine, params: Value) -> Outcome {
    let params: AddParams = parse(params)?;
    if params.inputs.is_empty() {
        return Err(invalid_params("inputs must not be empty"));
    }
    check_categories(engine, &params)?;
    let shared = Shared::new(&params.options).map_err(|error| error.within(OPTIONS))?;
    let directory = directory(params.options.directory.as_deref())?;
    let queue = params.options.queue.as_deref().map(queue_id).transpose()?;
    let inputs = links(&params.inputs)?;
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
        let options = format!("inputs[{index}].options");
        adds.push(new_job(job, input, &shared).map_err(|error| error.within(&options))?);
    }
    let added = engine
        .add_all(adds, params.on_duplicate)
        .await
        .map_err(app_error)?;
    reply(&add_result(engine, &added))
}

/// What `job.add` answers: the jobs it added and skipped, and the entries
/// whose request options were not applied, and those it left out.
fn add_result(engine: &Engine, added: &Added) -> AddResult {
    AddResult {
        jobs: added.jobs.iter().map(|job| job_view(engine, job)).collect(),
        skipped: added.skipped.iter().map(|job| job_view(engine, job)).collect(),
        request_options_not_applied: added
            .unapplied_contexts
            .iter()
            .map(|&index| wire_index(index))
            .collect(),
        not_added: added
            .not_added
            .iter()
            .map(|&index| NotAdded {
                index: wire_index(index),
                reason: NotAddedReason::FileExists,
            })
            .collect(),
    }
}

/// Each entry's input, in order, or the first refusal.
fn links(inputs: &[AddInput]) -> Result<Vec<Locator>, RpcError> {
    let links = inputs.iter().enumerate();
    links.map(|(index, input)| link(index, input)).collect()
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
pub(crate) fn directory(folder: Option<&str>) -> Result<Option<PathBuf>, RpcError> {
    let directory = folder.map(PathBuf::from);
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

/// Refuses a category that is not one, naming where it was given.
fn check_categories(engine: &Engine, params: &AddParams) -> Result<(), RpcError> {
    let shared = params.options.category.iter().map(|id| (OPTIONS.to_owned(), id));
    let own = params
        .inputs
        .iter()
        .enumerate()
        .filter_map(|(index, input)| match input {
            AddInput::Entry(entry) => entry.category.as_ref().map(|id| (format!("inputs[{index}]"), id)),
            AddInput::Input(_) => None,
        });
    for (prefix, id) in shared.chain(own) {
        engine
            .check_category(id)
            .map_err(|error| app_error_within(&prefix, error))?;
    }
    Ok(())
}

/// What every job of one `job.add` takes from its shared options, unless
/// its entry gives its own.
#[derive(Clone)]
struct Shared {
    context: RequestContext,
    max_connections: Option<u16>,
    conflict: Option<ConflictPolicy>,
    download_limit: Option<u64>,
    category: Option<String>,
}

impl Shared {
    fn new(options: &AddOptions) -> Result<Self, EntryError> {
        let context = request_context(&options.request())?;
        request_rules::check(&context)?;
        check_connections(options.max_connections)?;
        check_limit(options.download_limit, LimitField::DownloadLimit)?;
        Ok(Self {
            context,
            max_connections: options.max_connections,
            conflict: options.conflict,
            download_limit: options.download_limit,
            category: options.category.clone(),
        })
    }
}

/// Why the shared options or one entry were refused.
enum EntryError {
    /// A request option or connection limit, by its path from the options.
    Option(RequestRefusal),
    /// The download limit.
    Limit(LimitRefusal),
    Other(RpcError),
}

impl From<RequestRefusal> for EntryError {
    fn from(refusal: RequestRefusal) -> Self {
        Self::Option(refusal)
    }
}

impl From<LimitRefusal> for EntryError {
    fn from(refusal: LimitRefusal) -> Self {
        Self::Limit(refusal)
    }
}

impl EntryError {
    /// The refusal, its path under `options`, where the options are.
    fn within(self, options: &str) -> RpcError {
        match self {
            Self::Option(refusal) => refused(refusal.within(options)),
            Self::Limit(refusal) => limit_refused(refusal, within(options, "downloadLimit")),
            Self::Other(error) => error,
        }
    }
}

/// An entry's own options in place of the shared ones of the same name.
struct Own {
    context: RequestContext,
    max_connections: Option<u16>,
    download_limit: Option<u64>,
    conflict: Option<ConflictPolicy>,
}

/// `job`, with the name, checksum, and options `input` gives it, and the
/// shared options it does not replace.
fn new_job(job: AddJob, input: &AddInput, shared: &Shared) -> Result<NewJob, EntryError> {
    let own = match input.own_options() {
        Some(options) => own_options(options, shared)?,
        None => Own {
            context: shared.context.clone(),
            max_connections: shared.max_connections,
            download_limit: shared.download_limit,
            conflict: shared.conflict,
        },
    };
    if let Err(refusal) = request_rules::check_sent_to(&own.context, &job.input) {
        if takes_shared(input, RequestField::Credentials) {
            return Err(EntryError::Other(refused(refusal.within(OPTIONS))));
        }
        return Err(EntryError::Option(refusal));
    }
    let (name, checksums, category) = match input {
        AddInput::Input(_) => (None, Vec::new(), None),
        AddInput::Entry(entry) => (
            entry.name.clone(),
            entry_checksums(entry).map_err(EntryError::Other)?,
            entry.category.clone(),
        ),
    };
    if own.conflict == Some(ConflictPolicy::Overwrite) && name.is_none() {
        return Err(unnamed_overwrite(input));
    }
    Ok(NewJob {
        job,
        name,
        checksums,
        conflict: own.conflict,
        context: own.context,
        max_connections: own.max_connections,
        download_limit: own.download_limit,
        category: category.or_else(|| shared.category.clone()),
    })
}

/// The refusal of `overwrite` for an input without its own name: the add
/// dialog shows the name a file is replaced under, which a server's
/// suggestion would change. The path is where the `overwrite` is.
fn unnamed_overwrite(input: &AddInput) -> EntryError {
    let refusal = RequestRefusal::new(RequestField::Conflict, OVERWRITE_NEEDS_NAME);
    let is_own = input.own_options().is_some_and(|own| own.conflict.is_some());
    if is_own {
        return EntryError::Option(refusal);
    }
    EntryError::Other(refused(refusal.within(OPTIONS)))
}

/// The shared options with an entry's own in place of those of the same
/// name, each checked as the shared ones are.
fn own_options(options: &OptionsChange, shared: &Shared) -> Result<Own, EntryError> {
    let change = request_change(options)?;
    change.check()?;
    check_connections(options.max_connections.flatten())?;
    check_limit(options.download_limit.flatten(), LimitField::DownloadLimit)?;
    let mut context = shared.context.clone();
    change.apply(&mut context);
    request_rules::check(&context)?;
    Ok(Own {
        context,
        max_connections: options.max_connections.unwrap_or(shared.max_connections),
        download_limit: options.download_limit.unwrap_or(shared.download_limit),
        conflict: options.conflict.or(shared.conflict),
    })
}

/// Whether `input` takes the shared `field` rather than its own. An input
/// has no answers of its own.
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
        RequestField::Conflict => own.conflict.is_none(),
        RequestField::Credentials => own.credentials.is_none(),
        RequestField::Answers => true,
    }
}
