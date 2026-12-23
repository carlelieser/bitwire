//! The job record an add makes of one input, before its name is settled.

use bw_core::ids::JobId;
use bw_core::locator::Locator;
use bw_core::ports::JobRecord;
use bw_core::text_bounds;

use super::{AddJob, NewJob};
use crate::edit::valid_name;
use crate::engine::absolute;
use crate::untouched::untouched;
use crate::{AppError, Engine, category, fresh, name};

impl Engine {
    /// The job `add` asks for, without its position, and its id when the
    /// name was chosen.
    pub(super) async fn record(&self, new: NewJob) -> Result<(JobRecord, Option<JobId>), AppError> {
        let (add, name) = (new.job, new.name.as_deref().map(valid_name).transpose()?);
        self.check(&add)?;
        let shared = &self.core.shared;
        let settings = shared.settings.get();
        if let Some(category) = &new.category {
            category::check(&settings.categories, category)?;
        }
        let queue = self.queue(add.queue.unwrap_or(self.default_queue)).await?;
        let is_placed = add.directory.is_none() && queue.directory.is_none();
        let directory = add.directory.or(queue.directory);
        let id = fresh::id(&*shared.jobs.clock, JobId::from_parts);
        let mut record = JobRecord {
            name: name.clone().unwrap_or_else(|| name::from_locator(&add.input)),
            directory: Some(directory.unwrap_or_else(|| settings.default_dir.clone())),
            checksums: new.checksums,
            max_connections: new.max_connections,
            download_limit: new.download_limit,
            conflict: new.conflict.unwrap_or(settings.conflict).into(),
            is_category_chosen: new.category.is_some(),
            category: new.category.unwrap_or_default(),
            is_folder_by_category: is_placed && settings.sort_by_category,
            created_at: shared.jobs.clock.wall(),
            ..untouched(id, queue.id, add.input)
        };
        category::assign(&mut record, &settings.categories, None);
        category::place(&mut record, &settings)
            .map_err(|refusal| AppError::SortedFolderTooLong { refusal, row: None })?;
        Ok((record, name.map(|_| id)))
    }

    /// Refuses a relative folder, a link or folder past its bound, and an
    /// input no protocol takes.
    fn check(&self, add: &AddJob) -> Result<(), AppError> {
        if let Some(directory) = &add.directory {
            absolute(directory)?;
        }
        text_bounds::check_input(&add.input).map_err(AppError::TooLong)?;
        self.check_input(&add.input)
    }

    /// Refuses an input no protocol takes, as an add does.
    pub fn check_input(&self, input: &Locator) -> Result<(), AppError> {
        if self.core.shared.protocol_for_input(input).is_none() {
            return Err(AppError::unsupported(input));
        }
        Ok(())
    }
}
