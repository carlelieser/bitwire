//! `job.add`: one job per input, with the shared options and each entry's
//! own, all added or none.

use bw_app::{AddJob, Batch, Engine, Facts, NewJob, check_connections};
use bw_core::api::RpcError;
use bw_core::api::add::{AddEntry, AddInput, AddOptions, AddParams};
use bw_core::api::request::OptionsChange;
use bw_core::checksum::Checksum;
use bw_core::limit_rules::{LimitField, LimitRefusal, check_limit};
use bw_core::path::ConflictPolicy;
use bw_core::request::RequestContext;
use bw_core::request_rules::{self, RequestField, RequestRefusal};
use serde_json::Value;

use crate::errors::invalid_params;
use crate::jobs::{OPTIONS, published_checksum, user_checksum};
use crate::names::too_many_rows;
use crate::queues::queue_id;
use crate::request::{limit_refused, refused, request_change, request_context, within};
use crate::{Bounds, Outcome, parse};

mod facts;
mod gate;
mod plugin;
mod result;
mod rows;

use gate::{check_private_torrent, check_torrents};
use result::add_result;
use rows::{add_refused, links, row_key};
pub(crate) use rows::{check_categories, directory, key_path, supported, unsupported_at};

/// Why `overwrite` was refused, without the input.
pub(crate) const OVERWRITE_NEEDS_NAME: &str =
    "overwrite needs the file's name, so the file it replaces is known";

/// Checks every input before adding any, so one bad input adds nothing.
pub async fn add(engine: &Engine, params: Value, bounds: &Bounds) -> Outcome {
    let params: AddParams = parse(params)?;
    check_shape(&params, bounds)?;
    let shared = shared_options(engine, &params)?;
    let directory = directory(params.options.directory.as_deref())?;
    let queue = params.options.queue.as_deref().map(queue_id).transpose()?;
    let inputs = links(engine, &params.inputs)?;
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
        let mut new = new_job(job, input, &shared).map_err(|error| error.within(&options))?;
        new.context.plugin = plugin::values(input, &params.options);
        new.key = row_key(index, input)?;
        new.facts = facts::of(index, input)?;
        check_private_torrent(index, input, &new)?;
        adds.push(new);
    }
    let locators: Vec<_> = adds.iter().map(|add| add.job.input.clone()).collect();
    check_torrents(&locators)?;
    let batch = Batch {
        on_duplicate: params.on_duplicate,
        start: params.options.start,
    };
    let added = engine
        .add_batch(adds, batch)
        .await
        .map_err(|error| add_refused(error, &params.inputs))?;
    add_result(engine, &added, bounds.listing)
}

/// The options every row shares, once the batch's category and each
/// row's own are known to be categories.
fn shared_options(engine: &Engine, params: &AddParams) -> Result<Shared, RpcError> {
    let own = params.inputs.iter().map(|input| match input {
        AddInput::Entry(entry) => entry.category.as_ref(),
        AddInput::Input(_) => None,
    });
    check_categories(engine, params.options.category.as_ref(), own)?;
    Shared::new(&params.options).map_err(|error| error.within(OPTIONS))
}

/// Refuses a call of no inputs or more than the bounds take, and plugin
/// values past theirs, before any input is read.
fn check_shape(params: &AddParams, bounds: &Bounds) -> Result<(), RpcError> {
    if params.inputs.is_empty() {
        return Err(invalid_params("inputs must not be empty"));
    }
    if params.inputs.len() > bounds.max_add_rows {
        return Err(too_many_rows(bounds.max_add_rows));
    }
    plugin::check(params)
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

/// What every job of one `job.add` takes from its shared options, unless
/// its entry gives its own.
#[derive(Clone)]
struct Shared {
    context: RequestContext,
    max_connections: Option<u16>,
    conflict: Option<ConflictPolicy>,
    download_limit: Option<u64>,
    category: Option<String>,
    is_private: bool,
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
            is_private: options.private,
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
    is_private: bool,
}

impl Own {
    /// The shared options alone, for an entry that gives none of its own.
    fn shared(shared: &Shared) -> Self {
        Self {
            context: shared.context.clone(),
            max_connections: shared.max_connections,
            download_limit: shared.download_limit,
            conflict: shared.conflict,
            is_private: shared.is_private,
        }
    }
}

/// `job`, with the name, checksum, and options `input` gives it, and the
/// shared options it does not replace.
fn new_job(job: AddJob, input: &AddInput, shared: &Shared) -> Result<NewJob, EntryError> {
    let own = match input.own_options() {
        Some(options) => own_options(options, shared)?,
        None => Own::shared(shared),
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
        key: None,
        facts: Facts::default(),
        is_private_download: own.is_private,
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
        is_private: options.private.unwrap_or(shared.is_private),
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
