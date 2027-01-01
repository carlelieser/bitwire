use bw_core::category::{Categories, Category, CategoryRefusal, FolderKept};
use bw_core::ids::JobId;
use bw_core::ports::{DomainEvent, JobMatch, JobOrder, JobQuery, JobRecord, Probe, StatePort};
use bw_core::text_bounds::{self, JobText, TooLong};

use crate::engine::Shared;
use crate::{AppError, Engine, Settings};

pub(crate) fn check(categories: &Categories, id: &str) -> Result<(), AppError> {
    match categories.get(id) {
        Some(_) => Ok(()),
        None => Err(AppError::Category(CategoryRefusal::unknown())),
    }
}

pub(crate) fn assign(job: &mut JobRecord, categories: &Categories, media_type: Option<&str>) {
    if !job.placement.is_category_chosen {
        job.placement.category = categories.assign(&job.source.name, media_type).to_owned();
    }
}

pub(crate) fn place(job: &mut JobRecord, settings: &Settings) -> Result<(), TooLong> {
    if !job.placement.is_folder_by_category {
        return Ok(());
    }
    let Some(folder) = settings
        .categories
        .folder(&job.placement.category, &settings.default_dir)
    else {
        return Ok(());
    };
    // A folder that is not valid Unicode is none a job can keep, so the job
    // stays where it was.
    let Some(text) = folder.to_str() else {
        return Ok(());
    };
    text_bounds::check(JobText::Directory, text)?;
    job.placement.directory = Some(folder);
    Ok(())
}

pub(crate) fn place_or_keep(job: &mut JobRecord, settings: &Settings) {
    if !job.placement.is_folder_by_category {
        return;
    }
    job.placement.folder_kept = match place(job, settings) {
        Ok(()) => None,
        Err(_) => Some(FolderKept::too_long(&job.placement.category)),
    };
}

impl Shared {
    pub(crate) fn placed(&self, job: &JobRecord, name: &str, probe: &Probe) -> JobRecord {
        let mut placed = job.clone();
        if job.placement.is_folder_by_category {
            let settings = self.settings.get();
            let media_type = probe.mime.as_ref().map(ToString::to_string);
            placed.source.name = name.to_owned();
            assign(&mut placed, &settings.categories, media_type.as_deref());
            place_or_keep(&mut placed, &settings);
        }
        placed
    }
}

impl Engine {
    pub fn check_category(&self, id: &str) -> Result<(), AppError> {
        check(&self.core.shared.settings.get().categories, id)
    }

    pub(crate) async fn set_category(&self, id: JobId, chosen: Option<String>) -> Result<(), AppError> {
        let live = &self.core.shared.settings;
        if let Some(category) = &chosen {
            check(&live.get().categories, category)?;
        }
        // Read again under the jobs lock: the category may be gone by now.
        let mut has_moved = false;
        let change = |job: &mut JobRecord| {
            let settings = live.get();
            let was_in = job.placement.category.clone();
            job.placement.is_category_chosen = chosen.is_some();
            if let Some(category) = &chosen {
                job.placement.category.clone_from(category);
            }
            let media_type = job.content.mime.clone();
            assign(job, &settings.categories, media_type.as_deref());
            keep_known(job, &settings);
            place_or_keep(job, &settings);
            has_moved = job.placement.category != was_in;
        };
        let jobs = &self.core.shared.jobs;
        jobs.update(id, change, Vec::new()).await?;
        jobs.events
            .publish(DomainEvent::JobUpdated { job: id, has_moved });
        Ok(())
    }
}

pub(crate) fn keep_known(job: &mut JobRecord, settings: &Settings) -> bool {
    if settings.categories.get(&job.placement.category).is_some() {
        return false;
    }
    job.placement.is_category_chosen = false;
    let media_type = job.content.mime.clone();
    assign(job, &settings.categories, media_type.as_deref());
    place_or_keep(job, settings);
    true
}

pub(crate) fn removed(current: &Categories, next: &Categories) -> Vec<String> {
    let is_gone = |category: &&Category| next.get(&category.id).is_none();
    current
        .all()
        .filter(is_gone)
        .map(|category| category.id.clone())
        .collect()
}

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

const PAGE: usize = 512;
