//! A job's category (FEATURES F-3.3): from its name's extension, else its
//! media type, until the person sets one; and, while category sorting
//! placed it, its folder, which follows the category until the file is
//! first named.

use bw_core::category::{Categories, Category, CategoryRefusal, FolderKept};
use bw_core::ids::JobId;
use bw_core::ports::{DomainEvent, JobMatch, JobOrder, JobQuery, JobRecord, Probe, StatePort};
use bw_core::text_bounds::{self, JobText, TooLong};

use crate::engine::Shared;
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

/// Puts a job that category sorting placed in its category's folder;
/// refuses a folder longer than a job's may be, and the job stays where it
/// was.
pub(crate) fn place(job: &mut JobRecord, settings: &Settings) -> Result<(), TooLong> {
    if !job.is_folder_by_category {
        return Ok(());
    }
    let Some(folder) = settings.categories.folder(&job.category, &settings.default_dir) else {
        return Ok(());
    };
    // A folder below a download folder that is not valid Unicode is none
    // a job can keep (#598), so the job stays where it was.
    let Some(text) = folder.to_str() else {
        return Ok(());
    };
    text_bounds::check(JobText::Directory, text)?;
    job.directory = Some(folder);
    Ok(())
}

/// Puts a job that category sorting placed in its category's folder,
/// unless that folder is longer than a job's may be: a job, added or being
/// added, then keeps the folder it has without its category's, which is
/// within the bound, and holds why until sorting places it (P-40).
pub(crate) fn place_or_keep(job: &mut JobRecord, settings: &Settings) {
    if !job.is_folder_by_category {
        return;
    }
    job.folder_kept = match place(job, settings) {
        Ok(()) => None,
        Err(_) => Some(FolderKept::too_long(&job.category)),
    };
}

impl Shared {
    /// The job as category sorting places a file named `name` of the
    /// probe's media type; as it is unless sorting chose its folder.
    pub(crate) fn placed(&self, job: &JobRecord, name: &str, probe: &Probe) -> JobRecord {
        let mut placed = job.clone();
        if job.is_folder_by_category {
            let settings = self.settings.get();
            let media_type = probe.mime.as_ref().map(ToString::to_string);
            placed.name = name.to_owned();
            assign(&mut placed, &settings.categories, media_type.as_deref());
            place_or_keep(&mut placed, &settings);
        }
        placed
    }
}

impl Engine {
    /// Refuses an id that names no category in effect.
    pub fn check_category(&self, id: &str) -> Result<(), AppError> {
        check(&self.core.shared.settings.get().categories, id)
    }

    /// Sets the job's category by hand, or with `None` hands it back to
    /// its name and media type. A folder sorting chose follows it.
    pub(crate) async fn set_category(&self, id: JobId, chosen: Option<String>) -> Result<(), AppError> {
        let live = &self.core.shared.settings;
        if let Some(category) = &chosen {
            check(&live.get().categories, category)?;
        }
        // Read again under the jobs lock: the category may be gone by now.
        let mut has_moved = false;
        let change = |job: &mut JobRecord| {
            let settings = live.get();
            let was_in = job.category.clone();
            job.is_category_chosen = chosen.is_some();
            if let Some(category) = &chosen {
                job.category.clone_from(category);
            }
            let media_type = job.mime.clone();
            assign(job, &settings.categories, media_type.as_deref());
            keep_known(job, &settings);
            place_or_keep(job, &settings);
            has_moved = job.category != was_in;
        };
        let jobs = &self.core.shared.jobs;
        jobs.update(id, change, Vec::new()).await?;
        jobs.events
            .publish(DomainEvent::JobUpdated { job: id, has_moved });
        Ok(())
    }
}

/// Hands a job whose category is not one of `settings`' back to the
/// rules; returns whether it did.
pub(crate) fn keep_known(job: &mut JobRecord, settings: &Settings) -> bool {
    if settings.categories.get(&job.category).is_some() {
        return false;
    }
    job.is_category_chosen = false;
    let media_type = job.mime.clone();
    assign(job, &settings.categories, media_type.as_deref());
    place_or_keep(job, settings);
    true
}

/// The ids of the categories `current` has and `next` does not.
pub(crate) fn removed(current: &Categories, next: &Categories) -> Vec<String> {
    let is_gone = |category: &&Category| next.get(&category.id).is_none();
    current
        .all()
        .filter(is_gone)
        .map(|category| category.id.clone())
        .collect()
}

/// The jobs in the categories `removed`, found through the store's
/// category match, each handed back to the rules of `next`.
pub(crate) async fn regained(
    state: &dyn StatePort,
    removed: &[String],
    next: &Settings,
) -> Result<Vec<JobRecord>, AppError> {
    let mut regained = Vec::new();
    for id in removed {
        let mut query = JobQuery {
            filter: JobMatch {
                category: Some(id.clone()),
                ..JobMatch::default()
            },
            order: JobOrder::default(),
            after: None,
            limit: PAGE,
        };
        loop {
            let page = state.find_jobs(&query).await?;
            query.after = page.next;
            let is_last = page.jobs.len() < PAGE;
            for mut job in page.jobs {
                keep_known(&mut job, next);
                regained.push(job);
            }
            if is_last {
                break;
            }
        }
    }
    Ok(regained)
}

/// Jobs read at once while handing a removed category's jobs back.
const PAGE: usize = 512;
