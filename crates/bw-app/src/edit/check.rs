//! What `job.update` checks before it changes anything.

use std::path::Path;

use bw_core::filename::{MAX_NAME_BYTES, sanitize};
use bw_core::limit_rules::{LimitField, check_limit};
use bw_core::path::ConflictPolicy;
use bw_core::ports::{JobRecord, StorageErrorKind, StoragePort};
use bw_core::request::RequestContext;
use bw_core::request_rules::{self, RequestField, RequestRefusal};

use super::JobChange;
use crate::engine::absolute;
use crate::request::check_connections;
use crate::{AppError, Engine};

impl Engine {
    /// Checks every part of `change` to `job` that can be checked before
    /// anything changes; returns the new name as it is stored.
    pub(super) async fn check_change(
        &self,
        job: &JobRecord,
        change: &JobChange,
    ) -> Result<Option<String>, AppError> {
        if let Some(queue) = change.queue {
            self.queue(queue).await?;
        }
        if let Some(directory) = &change.directory {
            absolute(directory)?;
            if job.directory.as_ref() != Some(directory) {
                writable(self.core.shared.storage.as_ref(), directory).await?;
            }
        }
        let name = change.name.as_deref().map(valid_name).transpose()?;
        if change.conflict == Some(ConflictPolicy::Overwrite) && name.is_none() {
            self.refuse_unnamed(job).await?;
        }
        change.request.check().map_err(AppError::RequestOption)?;
        if let Some(Some(credentials)) = &change.request.credentials {
            let given = RequestContext {
                credentials: Some(credentials.clone()),
                ..RequestContext::default()
            };
            request_rules::check_sent_to(&given, &job.input).map_err(AppError::RequestOption)?;
        }
        check_connections(change.max_connections.flatten()).map_err(AppError::RequestOption)?;
        check_limit(change.download_limit.flatten(), LimitField::DownloadLimit)?;
        Ok(name)
    }

    /// Refuses `overwrite` for a job whose name the server may still
    /// change: the job editor shows the name a file is replaced under.
    async fn refuse_unnamed(&self, job: &JobRecord) -> Result<(), AppError> {
        let resources = self.core.shared.jobs.state.resources(job.id).await?;
        if resources.is_empty() {
            let reason = "overwrite needs the file's name, so the file it replaces is known";
            let refusal = RequestRefusal::new(RequestField::Conflict, reason);
            return Err(AppError::RequestOption(refusal));
        }
        Ok(())
    }
}

/// Refuses a folder the job's file could not go in: the folder itself, or,
/// as `relocate` creates a missing one, the nearest folder above it.
async fn writable(storage: &dyn StoragePort, folder: &Path) -> Result<(), AppError> {
    let mut missing = None;
    for candidate in folder.ancestors() {
        match storage.check_folder(candidate).await {
            Err(error) if error.kind == StorageErrorKind::NotFound => {
                missing.get_or_insert(error);
            }
            checked => return checked.map_err(AppError::Storage),
        }
    }
    Err(AppError::Storage(
        missing.expect("a path's ancestors start with itself"),
    ))
}

/// A name that is a file name as given, apart from surrounding spaces.
pub(crate) fn valid_name(text: &str) -> Result<String, AppError> {
    let trimmed = text.trim();
    if trimmed.len() > MAX_NAME_BYTES {
        let reason = format!("a file name may hold at most {MAX_NAME_BYTES} bytes");
        return Err(AppError::InvalidInput(reason));
    }
    let cleaned = sanitize(trimmed);
    if trimmed.is_empty() || cleaned != trimmed {
        return Err(AppError::InvalidInput(format!("{text:?} is not a file name")));
    }
    Ok(cleaned)
}
