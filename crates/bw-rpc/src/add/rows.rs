//! What `job.add` and `job.previewNames` refuse of their rows before
//! anything else: links, the folder, categories, and inputs no protocol
//! takes, each at its place in the params.

use std::path::PathBuf;

use bw_app::{AppError, Engine};
use bw_core::add_key::AddKey;
use bw_core::api::add::AddInput;
use bw_core::api::{ErrorData, ErrorField, ErrorKind, RpcError};
use bw_core::folder_rule::FolderRule;
use bw_core::locator::Locator;
use bw_core::request_rules;
use bw_core::text_bounds::{self, JobText};

use crate::errors::app_error;
use crate::errors::too_long;
use crate::jobs::{OPTIONS, locator_at};
use crate::request::{app_error_within, refused};

/// Each entry's input, in order, or the first refusal.
pub(super) fn links(engine: &Engine, inputs: &[AddInput]) -> Result<Vec<Locator>, RpcError> {
    let links = inputs.iter().enumerate();
    links.map(|(index, input)| link(engine, index, input)).collect()
}

/// The entry's input, refused at its own path when the login it holds could
/// not be sent; the engine moves that login into the credentials.
fn link(engine: &Engine, index: usize, input: &AddInput) -> Result<Locator, RpcError> {
    let link = locator_at(engine, input.input(), &input_path(index, input))?;
    if let Err(refusal) = request_rules::take_login(link.clone()) {
        return Err(refused(refusal.at(&input_path(index, input))));
    }
    Ok(link)
}

/// The row's add key, refused at its path unless it is 32 hex digits.
pub(super) fn row_key(index: usize, input: &AddInput) -> Result<Option<AddKey>, RpcError> {
    let AddInput::Entry(entry) = input else {
        return Ok(None);
    };
    let Some(text) = entry.key.as_deref() else {
        return Ok(None);
    };
    let key = AddKey::parse(text).ok_or_else(|| {
        let mut data = ErrorData::of(ErrorKind::InvalidParams);
        data.field = Some(ErrorField::Key);
        data.path = Some(key_path(index));
        RpcError::with_data(data, "a key is 32 hex digits")
    })?;
    Ok(Some(key))
}

/// Where the row's key is in the params.
pub(crate) fn key_path(index: usize) -> String {
    format!("inputs[{index}].key")
}

/// Where the entry's input is in the params.
pub(super) fn input_path(index: usize, input: &AddInput) -> String {
    match input {
        AddInput::Input(_) => format!("inputs[{index}]"),
        AddInput::Entry(_) => format!("inputs[{index}].input"),
    }
}

/// Refuses an input no protocol takes at `path`, where it is in the params,
/// so the add dialog knows the row.
pub(crate) fn supported(engine: &Engine, input: &Locator, path: &str) -> Result<(), RpcError> {
    engine
        .check_input(input)
        .map_err(|error| unsupported_at(error, path))
}

/// The engine's refusal of an add, at the input's place in the params when
/// it names the row of an input no protocol takes. The engine checks that
/// row by row as it records them, so the path changes no refusal's order.
pub(super) fn add_refused(error: AppError, inputs: &[AddInput]) -> RpcError {
    match error {
        AppError::Unsupported { row: Some(row), .. } => match inputs.get(row) {
            Some(input) => unsupported_at(error, &input_path(row, input)),
            None => app_error(error),
        },
        AppError::PathTooLong {
            refusal,
            row: Some(row),
        } => too_long(refusal, &format!("inputs[{row}]")),
        _ => app_error(error),
    }
}

/// The refusal of an input no protocol takes, or of a file on another
/// machine, at `path`.
pub(crate) fn unsupported_at(error: AppError, path: &str) -> RpcError {
    let mut data = ErrorData::of(ErrorKind::UnsupportedLocator);
    data.path = Some(path.to_owned());
    if let AppError::Unsupported { rule: Some(rule), .. } = &error {
        data.rule = Some((*rule).into());
    }
    RpcError::with_data(data, error.to_string())
}

/// The call's folder, which must be absolute and within a job's bound.
pub(crate) fn directory(folder: Option<&str>) -> Result<Option<PathBuf>, RpcError> {
    if let Some(text) = folder {
        let path = format!("{OPTIONS}.directory");
        text_bounds::check(JobText::Directory, text).map_err(|refusal| too_long(refusal, &path))?;
    }
    let directory = folder.map(PathBuf::from);
    if directory.as_deref().is_some_and(|folder| !folder.is_absolute()) {
        return Err(not_absolute(&format!("{OPTIONS}.directory")));
    }
    Ok(directory)
}

/// A folder that is not a full path by the engine's own rules, at `path`.
fn not_absolute(path: &str) -> RpcError {
    let mut data = ErrorData::of(ErrorKind::InvalidInput);
    data.field = Some(ErrorField::Directory);
    data.path = Some(path.to_owned());
    data.rule = Some(FolderRule::NotAbsolute.into());
    RpcError::with_data(data, "directory must be an absolute path")
}

/// Refuses a category that is not one, naming where it was given: the
/// shared one under the options, each input's own under its entry.
pub(crate) fn check_categories<'a>(
    engine: &Engine,
    shared: Option<&'a String>,
    own: impl Iterator<Item = Option<&'a String>>,
) -> Result<(), RpcError> {
    let shared = shared.map(|id| (OPTIONS.to_owned(), id));
    let own = own
        .enumerate()
        .filter_map(|(index, id)| id.map(|id| (format!("inputs[{index}]"), id)));
    for (prefix, id) in shared.into_iter().chain(own) {
        engine
            .check_category(id)
            .map_err(|error| app_error_within(&prefix, error))?;
    }
    Ok(())
}
