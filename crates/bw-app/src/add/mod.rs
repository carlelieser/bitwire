//! `job.add`: new downloads, and what happens to inputs that already have a job.

mod existing;
mod preview;
mod record;
mod writes;
pub use preview::{PreviewRow, RowAnswer};

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use bw_core::api::add::OnDuplicate;
use bw_core::checksum::Checksum;
use bw_core::ids::{JobId, QueueId};
use bw_core::limit_rules::{LimitField, check_limit};
use bw_core::locator::Locator;
use bw_core::path::ConflictPolicy;
use bw_core::ports::{DomainEvent, JobRecord, SealedContext};
use bw_core::request::RequestContext;
use bw_core::request_rules::{self, RequestRefusal};

use crate::request::check_connections;
use crate::torrent::{TorrentRow, magnet_row};
use crate::{AppError, Engine, category, link_logins};
use writes::new_writes;

/// A new download.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddJob {
    pub input: Locator,
    /// Absolute folder; `None` uses the queue's, else `storage.default_dir`.
    pub directory: Option<PathBuf>,
    /// `None` adds to the default queue.
    pub queue: Option<QueueId>,
}

/// A new download with the options beyond its folder and queue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewJob {
    pub job: AddJob,
    /// The file's name, which no server suggestion replaces.
    pub name: Option<String>,
    /// What the user says the file's digest is, and one published next to
    /// it, each with its origin.
    pub checksums: Vec<Checksum>,
    /// What the job does when a file has its name; `None` takes
    /// `storage.conflict` as it is now, and the job keeps it.
    pub conflict: Option<ConflictPolicy>,
    /// What its requests carry; stored sealed, and only when not empty.
    pub context: RequestContext,
    /// Its own connection limit; `None` uses `connections.per_job`.
    pub max_connections: Option<u16>,
    /// The category the person chose; `None` takes the one its name gives.
    pub category: Option<String>,
    /// Its own download limit in bytes per second; `None` has none.
    pub download_limit: Option<u64>,
}

impl From<AddJob> for NewJob {
    fn from(job: AddJob) -> Self {
        Self {
            job,
            name: None,
            checksums: Vec::new(),
            conflict: None,
            context: RequestContext::default(),
            max_connections: None,
            category: None,
            download_limit: None,
        }
    }
}

/// The jobs one add stores, besides their records.
#[derive(Default)]
struct Extras {
    /// Jobs whose name was chosen.
    named: HashSet<JobId>,
    sealed: HashMap<JobId, SealedContext>,
    /// Each job's position in the adds.
    positions: HashMap<JobId, usize>,
    /// Jobs `ConflictPolicy::Skip` left out for a file with their name.
    left_out: HashSet<JobId>,
    /// What torrent jobs store beside their rows.
    torrents: HashMap<JobId, TorrentRow>,
}

/// Each job's request context and its position in the adds.
type Contexts = HashMap<JobId, (usize, RequestContext)>;

/// The positions of the adds whose context no job took, in order.
fn unsealed(contexts: &Contexts, extras: &Extras) -> Vec<usize> {
    let mut positions: Vec<usize> = contexts
        .iter()
        .filter(|(id, _)| !extras.sealed.contains_key(id) && !extras.left_out.contains(id))
        .map(|(_, (position, _))| *position)
        .collect();
    positions.sort_unstable();
    positions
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

/// `new` with its login moved, its options checked, and a magnet link
/// read as a torrent row when it has none, refused as row `index`.
fn checked(
    new: NewJob,
    torrent: Option<TorrentRow>,
    index: usize,
) -> Result<(NewJob, Option<TorrentRow>), AppError> {
    let mut new = login_moved(new).map_err(AppError::RequestOption)?;
    request_rules::check(&new.context).map_err(AppError::RequestOption)?;
    request_rules::check_sent_to(&new.context, &new.job.input).map_err(AppError::RequestOption)?;
    check_connections(new.max_connections).map_err(AppError::RequestOption)?;
    check_limit(new.download_limit, LimitField::DownloadLimit)?;
    let torrent = match torrent {
        Some(torrent) => Some(torrent),
        None => magnet_row(&mut new).map_err(|error| error.at_row(index))?,
    };
    Ok((new, torrent))
}

/// What `Engine::add_all` did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Added {
    pub jobs: Vec<JobRecord>,
    /// Existing jobs `OnDuplicate::Skip` left in place of an input.
    pub skipped: Vec<JobRecord>,
    /// The positions in the adds of those left out as duplicates that
    /// carried request options, which no job took: the existing job keeps
    /// its own. In order.
    pub unapplied_contexts: Vec<usize>,
    /// The positions of those `ConflictPolicy::Skip` left out: each chose
    /// a name a file already has. In order.
    pub not_added: Vec<usize>,
}

impl Engine {
    /// Adds a job, whether or not another has the same input. A job that
    /// skips a file with the name it chose is refused.
    pub async fn add(&self, add: impl Into<NewJob>) -> Result<JobRecord, AppError> {
        let new: NewJob = add.into();
        let name = new.name.clone().unwrap_or_default();
        let added = self.add_all(vec![new], OnDuplicate::Add).await?;
        added.jobs.into_iter().next().ok_or(AppError::NameTaken(name))
    }

    /// Adds every job or, when one is refused, none. A job whose name
    /// another job holds in its folder is numbered, and so is one whose name
    /// a file has under `ConflictPolicy::Rename`. A job's folder is fixed
    /// now, so a later change to `storage.default_dir` leaves its part file
    /// where it is, unless category sorting chose it: then it follows the
    /// category until the file is first named.
    pub async fn add_all(
        &self,
        adds: Vec<impl Into<NewJob>>,
        on_duplicate: OnDuplicate,
    ) -> Result<Added, AppError> {
        let rows = adds.into_iter().map(|add| (add.into(), None)).collect();
        self.add_rows(rows, on_duplicate).await
    }

    /// Adds every row or, when one is refused, none; a row with a torrent
    /// stores it with its job, and a magnet link without one is read as
    /// one. A refused row is the first by position, whatever refused it.
    pub(crate) async fn add_rows(
        &self,
        rows: Vec<(NewJob, Option<TorrentRow>)>,
        on_duplicate: OnDuplicate,
    ) -> Result<Added, AppError> {
        let _adding = self.core.adding.lock().await;
        let (mut records, mut extras, contexts) = self.records_of(rows).await?;
        let skipped = if on_duplicate == OnDuplicate::Add {
            Vec::new()
        } else {
            self.settle_duplicates(&mut records, on_duplicate).await?
        };
        let not_added = self.leave_out_existing(&mut records, &mut extras).await?;
        self.seal_kept(&records, &contexts, &mut extras).await?;
        let unapplied_contexts = unsealed(&contexts, &extras);
        let _naming = self.core.shared.naming.lock().await;
        self.number_taken(&mut records, &extras.positions).await?;
        self.store_new(&mut records, &extras).await?;
        Ok(Added {
            jobs: records,
            skipped,
            unapplied_contexts,
            not_added,
        })
    }

    /// The record each row makes, with what the add stores beside them.
    async fn records_of(
        &self,
        rows: Vec<(NewJob, Option<TorrentRow>)>,
    ) -> Result<(Vec<JobRecord>, Extras, Contexts), AppError> {
        let mut records = Vec::with_capacity(rows.len());
        let mut extras = Extras::default();
        let mut contexts = HashMap::new();
        for (index, (new, torrent)) in rows.into_iter().enumerate() {
            let (new, torrent) = checked(new, torrent, index)?;
            let context = new.context.clone();
            let suggested = torrent.as_ref().map(|torrent| torrent.name.as_str());
            let (mut record, chosen_name) = self
                .record(new, suggested)
                .await
                .map_err(|error| error.at_row(index))?;
            if let Some(torrent) = torrent {
                torrent.shape(&mut record);
                extras.torrents.insert(record.id, torrent);
            }
            extras.named.extend(chosen_name);
            extras.positions.insert(record.id, index);
            if !context.is_empty() {
                contexts.insert(record.id, (index, context));
            }
            records.push(record);
        }
        Ok((records, extras, contexts))
    }

    /// Seals the contexts of the jobs that are added, once duplicates are
    /// settled, so no key is made for an add that adds nothing.
    async fn seal_kept(
        &self,
        records: &[JobRecord],
        contexts: &HashMap<JobId, (usize, RequestContext)>,
        extras: &mut Extras,
    ) -> Result<(), AppError> {
        let sealer = &self.core.shared.contexts;
        for record in records {
            let Some((_, context)) = contexts.get(&record.id) else {
                continue;
            };
            let sealed = sealer.seal(record, record.context_revision, context).await?;
            extras.sealed.insert(record.id, sealed);
        }
        Ok(())
    }

    /// Stores the jobs with their sealed contexts; a chosen name is stored
    /// as the job's resource, so the server's suggestion does not replace
    /// it. Each category is checked again under the jobs lock, as one may
    /// have been removed since the add read the settings.
    async fn store_new(&self, records: &mut [JobRecord], extras: &Extras) -> Result<(), AppError> {
        let shared = &self.core.shared;
        let jobs = &shared.jobs;
        for (position, record) in (jobs.next_position().await?..).zip(records.iter_mut()) {
            record.position = position;
        }
        let held = jobs.hold().await;
        let settings = shared.settings.get();
        for record in records.iter_mut() {
            category::keep_known(record, &settings);
        }
        held.commit(new_writes(records, extras, &*jobs.clock)).await?;
        drop(held);
        for record in records.iter() {
            jobs.events.publish(DomainEvent::JobAdded {
                job: record.id,
                queue: record.queue,
            });
        }
        self.core.kick();
        Ok(())
    }
}
