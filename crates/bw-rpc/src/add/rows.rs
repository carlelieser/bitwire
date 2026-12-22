//! What `job.add` and `job.previewNames` refuse of their rows before
//! anything else: links, the folder, and categories, each at its place in
//! the params.

use std::path::PathBuf;

use bw_app::Engine;
use bw_core::api::add::{AddInput, AddParams};
use bw_core::api::{ErrorKind, RpcError};
use bw_core::locator::Locator;
use bw_core::request_rules;

use crate::jobs::{OPTIONS, locator};
use crate::request::{app_error_within, refused};

/// Each entry's input, in order, or the first refusal.
pub(super) fn links(inputs: &[AddInput]) -> Result<Vec<Locator>, RpcError> {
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

/// Refuses a category that is not one, naming where it was given.
pub(super) fn check_categories(engine: &Engine, params: &AddParams) -> Result<(), RpcError> {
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
