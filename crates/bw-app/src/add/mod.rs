//! `job.add`: new downloads, and what happens to inputs that already have a job.

mod existing;
mod facts;
mod fingerprint;
mod keys;
mod preview;
mod record;
mod writes;
pub use facts::Facts;
pub use preview::{PreviewRow, RowAnswer};

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use bw_core::add_key::AddKey;
use bw_core::api::add::{AddStart, OnDuplicate};
use bw_core::checksum::Checksum;
use bw_core::ids::{JobId, QueueId};
use bw_core::locator::Locator;
use bw_core::path::ConflictPolicy;
use bw_core::ports::{DomainEvent, JobRecord, SealedContext};
use bw_core::request::RequestContext;

use crate::torrent::TorrentRow;
use crate::{AppError, Engine, category};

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
    /// The add key of its row, which the job holds once added.
    pub key: Option<AddKey>,
    /// What its probe found, as the add dialog sent it.
    pub facts: Facts,
    /// A private download (FEATURES F-7.3).
    pub is_private_download: bool,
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
            key: None,
            facts: Facts::default(),
            is_private_download: false,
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
    /// Each keyed job's key and fingerprint.
    keys: HashMap<JobId, keys::Keyed>,
    /// What torrent jobs store beside their rows.
    torrents: HashMap<JobId, TorrentRow>,
}

/// The positions of the adds whose context no job took, in order.
fn unsealed(contexts: &HashMap<JobId, (usize, RequestContext)>, extras: &Extras) -> Vec<usize> {
    let mut positions: Vec<usize> = contexts
        .iter()
        .filter(|(id, _)| !extras.sealed.contains_key(id) && !extras.left_out.contains(id))
        .map(|(_, (position, _))| *position)
        .collect();
    positions.sort_unstable();
    positions
}

/// What one add does as a whole: with an input an existing job has, and
/// how its jobs begin.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Batch {
    pub on_duplicate: OnDuplicate,
    pub start: AddStart,
}

/// The records of an add's rows, what they store beside them, and their
/// contexts by job, each with its row's position.
type Recorded = (Vec<JobRecord>, Extras, HashMap<JobId, (usize, RequestContext)>);

/// One row an add records: its job, its key, and its torrent.
type Row = (NewJob, Option<keys::Keyed>, Option<TorrentRow>);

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
    /// The positions of the rows whose key a job held for the same row,
    /// each with that job, which they added nothing beside. In order.
    pub same_add: Vec<(usize, JobId)>,
}

impl Engine {
    /// Adds a job, whether or not another has the same input. A job that
    /// skips a file with the name it chose is refused.
    pub async fn add(&self, add: impl Into<NewJob>) -> Result<JobRecord, AppError> {
        let new: NewJob = add.into();
        let name = new.name.clone().unwrap_or_default();
        let added = self.add_all(vec![new], OnDuplicate::Add).await?;
        if let Some(&(_, id)) = added.same_add.first() {
            return self.job(id).await;
        }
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
        let batch = Batch {
            on_duplicate,
            start: AddStart::Queued,
        };
        self.add_batch(adds, batch).await
    }

    /// As [`add_all`](Self::add_all), each job begun as `batch.start` says
    /// in the write that stores it.
    pub async fn add_batch(&self, adds: Vec<impl Into<NewJob>>, batch: Batch) -> Result<Added, AppError> {
        let rows = adds.into_iter().map(|add| (add.into(), None)).collect();
        self.add_rows(rows, batch).await
    }

    /// Adds every row or, when one is refused, none; a row with a torrent
    /// stores it with its job, and a magnet link without one is read as
    /// one.
    pub(crate) async fn add_rows(
        &self,
        rows: Vec<(NewJob, Option<TorrentRow>)>,
        batch: Batch,
    ) -> Result<Added, AppError> {
        let on_duplicate = batch.on_duplicate;
        let _adding = self.core.adding.lock().await;
        let rows = rows.into_iter().enumerate();
        let rows = rows.map(|(index, (new, torrent))| record::with_torrent(new, torrent, index));
        let (news, torrents): (Vec<_>, Vec<_>) = rows.collect::<Result<Vec<_>, _>>()?.into_iter().unzip();
        let keyed = keys::keyed(&news, batch.start)?;
        let same = self.same_adds(&keyed).await?;
        let repeats = keys::repeats(&news, on_duplicate);
        let rows = news.into_iter().zip(keyed).zip(torrents);
        let rows = rows
            .map(|((new, keyed), torrent)| (new, keyed, torrent))
            .enumerate();
        let rows = rows.filter(|(index, _)| !same.contains_key(index)).collect();
        let (mut records, mut extras, contexts) = self.row_records(rows).await?;
        let repeat = |id: &JobId| extras.positions.get(id).is_some_and(|row| repeats.contains(row));
        records.retain(|record| !repeat(&record.id));
        records
            .iter_mut()
            .for_each(|record| record.state = record::begun(batch.start));
        let skipped = self.skip_duplicates(&mut records, on_duplicate, &same).await?;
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
            same_add: same.into_iter().collect(),
        })
    }

    /// The records of `rows`, each with its position in the adds, and what
    /// they store beside them: their chosen names, keys, torrents, and
    /// contexts.
    async fn row_records(&self, rows: Vec<(usize, Row)>) -> Result<Recorded, AppError> {
        let mut records = Vec::with_capacity(rows.len());
        let mut extras = Extras::default();
        let mut contexts = HashMap::new();
        for (index, (new, keyed, torrent)) in rows {
            let context = new.context.clone();
            let suggested = torrent.as_ref().map(|torrent| torrent.name.as_str());
            let recorded = self.record(new, suggested).await;
            let (mut record, chosen_name) = recorded.map_err(|error| error.at_row(index))?;
            if let Some(torrent) = torrent {
                torrent.shape(&mut record);
                extras.torrents.insert(record.id, torrent);
            }
            extras.named.extend(chosen_name);
            extras.positions.insert(record.id, index);
            extras.keys.extend(keyed.map(|keyed| (record.id, keyed)));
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
        held.commit(writes::new_writes(records, extras, &*jobs.clock))
            .await?;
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
