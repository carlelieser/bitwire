//! The job record an add makes of one input, before its name is settled.

use bw_core::api::ErrorField;
use bw_core::api::add::AddStart;
use bw_core::ids::JobId;
use bw_core::job::{PauseReason, State};
use bw_core::limit_rules::{LimitField, check_limit};
use bw_core::locator::{self, Locator};
use bw_core::ports::JobRecord;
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
    /// The job `add` asks for, without its position, and its id when the
    /// name was chosen; `suggested` names it when no name was.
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
        let mut record = JobRecord {
            name: name.clone().unwrap_or_else(|| match suggested {
                Some(suggested) => suggested.to_owned(),
                None => name::from_locator(&add.input),
            }),
            directory: Some(directory.unwrap_or_else(|| settings.default_dir.clone())),
            checksums: new.checksums,
            max_connections: new.max_connections,
            download_limit: new.download_limit,
            conflict: new.conflict.unwrap_or(settings.conflict).into(),
            is_category_chosen: new.category.is_some(),
            category: new.category.unwrap_or_default(),
            is_folder_by_category: is_placed && settings.sort_by_category,
            is_private_download: new.is_private_download,
            created_at: shared.jobs.clock.wall(),
            ..untouched(id, queue.id, add.input)
        };
        category::assign(&mut record, &settings.categories, None);
        category::place_or_keep(&mut record, &settings);
        check_path(&record, is_placed)?;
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

    /// Refuses an input no protocol takes, or one whose host is an
    /// unspecified address, as an add does.
    pub fn check_input(&self, input: &Locator) -> Result<(), AppError> {
        AppError::check_target(input)?;
        if self.core.shared.protocol_for_input(input).is_none() {
            return Err(AppError::unsupported(input));
        }
        Ok(())
    }

    /// Refuses input text that names a file on another machine, before
    /// it is read as a locator, so nothing opens it (#464).
    pub fn check_local(&self, input: &str) -> Result<(), AppError> {
        let drives = &*self.core.shared.drives;
        locator::check_local(input, drives).map_err(|refusal| AppError::network_path(refusal.input))
    }
}

/// Refuses a job whose file's path, its folder and name together, would
/// pass a job's folder bound, in a folder given or kept, not its
/// category's: no other folder can hold it, so it never keeps a folder in
/// place of this one (P-40). A folder that is not valid Unicode is refused
/// by the field it came from: the download folder's, when the add `is_placed`
/// with none of its own or its queue's (#598).
fn check_path(record: &JobRecord, is_placed: bool) -> Result<(), AppError> {
    let field = match is_placed {
        true => ErrorField::StorageDefaultDir,
        false => ErrorField::Directory,
    };
    if let Some(folder) = &record.directory {
        unicode(folder, field)?;
    }
    let is_sorted = record.is_folder_by_category && record.folder_kept.is_none();
    let Some(folder) = record.directory.as_ref().filter(|_| !is_sorted) else {
        return Ok(());
    };
    let path = folder.join(&record.name);
    text_bounds::check(JobText::Directory, unicode(&path, field)?)
        .map_err(|refusal| AppError::PathTooLong { refusal, row: None })
}

/// `new` with its login moved out of its link, refused when an option is
/// not one it may send.
pub(super) fn checked(new: NewJob) -> Result<NewJob, AppError> {
    let new = login_moved(new).map_err(AppError::RequestOption)?;
    request_rules::check(&new.context).map_err(AppError::RequestOption)?;
    request_rules::check_sent_to(&new.context, &new.job.input).map_err(AppError::RequestOption)?;
    check_connections(new.max_connections).map_err(AppError::RequestOption)?;
    check_limit(new.download_limit, LimitField::DownloadLimit)?;
    Ok(new)
}

/// `new` with the user name and password its link holds moved into its
/// credentials, unless it has its own, and gone from the link it stores
/// and reports.
fn login_moved(mut new: NewJob) -> Result<NewJob, RequestRefusal> {
    let (input, login) = request_rules::take_login(new.job.input)?;
    new.job.input = input;
    link_logins::adopt(&mut new.context, login);
    Ok(new)
}

/// `new` checked, and a magnet link read as a torrent row when it has
/// none, refused as row `index`.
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

/// The state a job of an add begins in.
pub(super) fn begun(start: AddStart) -> State {
    match start {
        AddStart::Queued => State::Queued,
        AddStart::Paused => State::Paused {
            reason: PauseReason::User,
            resume_step: None,
        },
    }
}
