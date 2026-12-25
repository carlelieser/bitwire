//! The checks of a folder and of the built-in settings that an engine's
//! start and its calls share.

use bw_core::text_bounds::{self, JobText};

use crate::{AppError, Settings};

/// Refuses built-in settings no engine can start with. A start's refusal
/// is logged, so the download folder, which can name the account, is said
/// by its key, never its path (A-76).
pub(super) fn check_defaults(settings: &Settings) -> Result<(), AppError> {
    absolute(&settings.default_dir).map_err(|error| match error {
        AppError::InvalidInput(_) => {
            AppError::InvalidInput("storage.default_dir is not an absolute folder".to_owned())
        }
        other => other,
    })?;
    match settings.tuning.invalid() {
        Some(problem) => Err(AppError::InvalidInput(problem)),
        None => Ok(()),
    }
}

pub(crate) fn absolute(folder: &std::path::Path) -> Result<(), AppError> {
    let text = folder.display().to_string();
    text_bounds::check(JobText::Directory, &text).map_err(AppError::TooLong)?;
    if folder.is_absolute() {
        return Ok(());
    }
    Err(AppError::InvalidInput(format!(
        "folder {} is not absolute",
        folder.display()
    )))
}
