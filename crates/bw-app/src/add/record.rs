use bw_core::api::ErrorField;
use bw_core::api::add::AddStart;
use bw_core::ids::JobId;
use bw_core::job::{PauseReason, State};
use bw_core::limit_rules::{LimitField, check_limit};
use bw_core::locator::{self, Locator};
use bw_core::ports::JobRecord;
use bw_core::ports::{JobContent, JobLimits, JobPlacement, JobSource, JobStatus};
use bw_core::request_rules::{self, RequestRefusal};
use bw_core::text_bounds::{self, JobText};

use super::{AddJob, NewJob};
use crate::edit::valid_name;
use crate::engine::{absolute, unicode};
use crate::request::check_connections;
use crate::torrent::{TorrentRow, magnet_row};
use crate::untouched::untouched;
use crate::{AppError, Engine, category, fresh, link_logins, name};

impl Engine {
    pub(super) async fn record(
        &self,
        new: NewJob,
        suggested: Option<&str>,
    ) -> Result<(JobRecord, Option<JobId>), AppError> {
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
        let fallback = name::from_locator(&add.input);
        let mut record = untouched(id, queue.id, add.input);
        record.source.name = name.clone().unwrap_or_else(|| match suggested {
            Some(suggested) => suggested.to_owned(),
            None => fallback,
        });
        record.placement.directory = Some(directory.unwrap_or_else(|| settings.default_dir.clone()));
        record.placement.is_category_chosen = new.category.is_some();
        record.placement.category = new.category.unwrap_or_default();
        record.placement.is_folder_by_category = is_placed && settings.sort_by_category;
        record.placement.is_private_download = new.is_private_download;
        record.placement.conflict = new.conflict.unwrap_or(settings.conflict).into();
        record.content.checksums = new.checksums;
        record.limits.max_connections = new.max_connections;
        record.limits.download_limit = new.download_limit;
        record.status.created_at = shared.jobs.clock.wall();
        category::assign(&mut record, &settings.categories, None);
        category::place_or_keep(&mut record, &settings);
        check_path(&record, is_placed)?;
        Ok((record, name.map(|_| id)))
    }

    fn check(&self, add: &AddJob) -> Result<(), AppError> {
        if let Some(directory) = &add.directory {
            absolute(directory)?;
        }
        text_bounds::check_input(&add.input).map_err(AppError::TooLong)?;
        self.check_input(&add.input)
    }

    pub fn check_input(&self, input: &Locator) -> Result<(), AppError> {
        AppError::check_target(input)?;
        if self.core.shared.protocol_for_input(input).is_none() {
            return Err(AppError::unsupported(input));
        }
        Ok(())
    }

    /// Runs before the text is read as a locator, so nothing opens a file on
    /// another machine.
    pub fn check_local(&self, input: &str) -> Result<(), AppError> {
        let drives = &*self.core.shared.drives;
        locator::check_local(input, drives).map_err(|refusal| AppError::network_path(refusal.input))
    }
}

/// Judged in the job's own folder, not its category's: no other folder can
/// hold the path, so none is kept in its place.
fn check_path(record: &JobRecord, is_placed: bool) -> Result<(), AppError> {
    let field = match is_placed {
        true => ErrorField::StorageDefaultDir,
        false => ErrorField::Directory,
    };
    if let Some(folder) = &record.placement.directory {
        unicode(folder, field)?;
    }
    let is_sorted = record.placement.is_folder_by_category && record.placement.folder_kept.is_none();
    let Some(folder) = record.placement.directory.as_ref().filter(|_| !is_sorted) else {
        return Ok(());
    };
    let path = folder.join(&record.source.name);
    text_bounds::check(JobText::Directory, unicode(&path, field)?)
        .map_err(|refusal| AppError::PathTooLong { refusal, row: None })
}

pub(super) fn checked(new: NewJob) -> Result<NewJob, AppError> {
    let new = login_moved(new).map_err(AppError::RequestOption)?;
    request_rules::check(&new.context).map_err(AppError::RequestOption)?;
    request_rules::check_sent_to(&new.context, &new.job.input).map_err(AppError::RequestOption)?;
    check_connections(new.max_connections).map_err(AppError::RequestOption)?;
    check_limit(new.download_limit, LimitField::DownloadLimit)?;
    Ok(new)
}

fn login_moved(mut new: NewJob) -> Result<NewJob, RequestRefusal> {
    let (input, login) = request_rules::take_login(new.job.input)?;
    new.job.input = input;
    link_logins::adopt(&mut new.context, login);
    Ok(new)
}

pub(super) fn with_torrent(
    new: NewJob,
    torrent: Option<TorrentRow>,
    index: usize,
) -> Result<(NewJob, Option<TorrentRow>), AppError> {
    let mut new = checked(new)?;
    let torrent = match torrent {
        Some(torrent) => Some(torrent),
        None => magnet_row(&mut new).map_err(|error| error.at_row(index))?,
    };
    Ok((new, torrent))
}

pub(super) fn begun(start: AddStart) -> State {
    match start {
        AddStart::Queued => State::Queued,
        AddStart::Paused => State::Paused {
            reason: PauseReason::User,
            resume_step: None,
        },
    }
}
