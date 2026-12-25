use std::path::Path;

use bw_core::api::ErrorField;
use bw_core::text_bounds::{self, JobText};

use crate::{AppError, FolderRefusal, Settings};

/// A start's refusal is logged, so the download folder, which can name the
/// account, is said by its key, never its path. A system download folder
/// that is not valid Unicode is no refusal: the engine starts with none.
pub(super) fn check_defaults(settings: &Settings) -> Result<(), AppError> {
    let checked = match settings.default_dir.to_str() {
        Some(_) => absolute(&settings.default_dir),
        None => Ok(()),
    };
    checked.map_err(|error| match error {
        AppError::Folder(_) => {
            AppError::InvalidInput("storage.default_dir is not an absolute folder".to_owned())
        }
        other => other,
    })?;
    match settings.tuning.invalid() {
        Some(problem) => Err(AppError::InvalidInput(problem)),
        None => Ok(()),
    }
}

pub(crate) fn absolute(folder: &Path) -> Result<(), AppError> {
    let text = unicode(folder, ErrorField::Directory)?;
    text_bounds::check(JobText::Directory, text).map_err(AppError::TooLong)?;
    if folder.is_absolute() {
        return Ok(());
    }
    Err(AppError::Folder(FolderRefusal::not_absolute(format!(
        "folder {text} is not absolute"
    ))))
}

/// No text of a path that is not valid Unicode names the same folder.
pub(crate) fn unicode(folder: &Path, field: ErrorField) -> Result<&str, AppError> {
    folder.to_str().ok_or(AppError::FolderNotUnicode(field))
}
