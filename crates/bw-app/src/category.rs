//! A job's category (FEATURES F-3.3): from its name's extension, else its
//! media type, until the person sets one; and, while category sorting
//! placed it, its folder, which follows the category until the file is
//! first named.

use bw_core::category::{Categories, CategoryRefusal};
use bw_core::ids::JobId;
use bw_core::ports::{DomainEvent, JobRecord, StateWrite};

use crate::jobs::Jobs;
use crate::{AppError, Engine, Settings};

/// Refuses an id that names no category.
pub(crate) fn check(categories: &Categories, id: &str) -> Result<(), AppError> {
    match categories.get(id) {
        Some(_) => Ok(()),
        None => Err(AppError::Category(CategoryRefusal::unknown())),
    }
}

/// Gives a job whose category the person did not set the one its name and
/// `media_type` belong to.
pub(crate) fn assign(job: &mut JobRecord, categories: &Categories, media_type: Option<&str>) {
    if !job.is_category_chosen {
        job.category = categories.assign(&job.name, media_type).to_owned();
    }
}

/// Puts a job that category sorting placed in its category's folder.
pub(crate) fn place(job: &mut JobRecord, settings: &Settings) {
    if !job.is_folder_by_category {
        return;
    }
    let folder = settings.categories.folder(&job.category, &settings.default_dir);
    job.directory = folder.or_else(|| job.directory.take());
}

impl Engine {
    /// Refuses an id that names no category in effect.
    pub fn check_category(&self, id: &str) -> Result<(), AppError> {
        check(&self.core.shared.settings.get().categories, id)
    }

    /// Sets the job's category by hand, or with `None` hands it back to
    /// its name and media type. A folder sorting chose follows it.
    pub(crate) async fn set_category(&self, id: JobId, chosen: Option<String>) -> Result<(), AppError> {
        let settings = self.core.shared.settings.get();
        if let Some(category) = &chosen {
            check(&settings.categories, category)?;
        }
        let change = |job: &mut JobRecord| {
            job.is_category_chosen = chosen.is_some();
            if let Some(category) = &chosen {
                job.category.clone_from(category);
            }
            let media_type = job.mime.clone();
            assign(job, &settings.categories, media_type.as_deref());
            place(job, &settings);
        };
        let jobs = &self.core.shared.jobs;
        jobs.update(id, change, Vec::new()).await?;
        jobs.events.publish(DomainEvent::JobUpdated { job: id });
        Ok(())
    }
}

/// Stores `writes` with the jobs whose category `next` no longer has, each
/// given the one its name and media type belong to now; returns those jobs.
pub(crate) async fn store_with_regained(
    jobs: &Jobs,
    next: &Settings,
    writes: Vec<StateWrite>,
) -> Result<Vec<JobId>, AppError> {
    let categories = &next.categories;
    let is_gone = |job: &JobRecord| categories.get(&job.category).is_none();
    let regain = |job: &mut JobRecord| {
        job.is_category_chosen = false;
        let media_type = job.mime.clone();
        assign(job, categories, media_type.as_deref());
        place(job, next);
    };
    jobs.update_where(is_gone, regain, writes).await
}
