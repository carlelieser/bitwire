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
use crate::{AppError, Engine, capture, category};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddJob {
    pub input: Locator,
    /// Absolute folder; `None` uses the queue's, else `storage.default_dir`.
    pub directory: Option<PathBuf>,
    /// `None` adds to the default queue.
    pub queue: Option<QueueId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewJob {
    pub job: AddJob,
    /// The file's name, which no server suggestion replaces.
    pub name: Option<String>,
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
    pub key: Option<AddKey>,
    pub facts: Facts,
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

#[derive(Default)]
struct Extras {
    named: HashSet<JobId>,
    sealed: HashMap<JobId, SealedContext>,
    positions: HashMap<JobId, usize>,
    left_out: HashSet<JobId>,
    keys: HashMap<JobId, keys::Keyed>,
    torrents: HashMap<JobId, TorrentRow>,
}

fn is_repeat(id: &JobId, positions: &HashMap<JobId, usize>, repeat_rows: &HashSet<usize>) -> bool {
    positions.get(id).is_some_and(|row| repeat_rows.contains(row))
}

fn unsealed(contexts: &HashMap<JobId, (usize, RequestContext)>, extras: &Extras) -> Vec<usize> {
    let mut positions: Vec<usize> = contexts
        .iter()
        .filter(|(id, _)| !extras.sealed.contains_key(id) && !extras.left_out.contains(id))
        .map(|(_, (position, _))| *position)
        .collect();
    positions.sort_unstable();
    positions
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Batch {
    pub on_duplicate: OnDuplicate,
    pub start: AddStart,
    /// The call came over the capture scope: its jobs are recorded for
    /// `capture.listRecent`, in the add's own write.
    pub is_capture: bool,
}

/// Contexts by job each carry their row's position.
type Recorded = (Vec<JobRecord>, Extras, HashMap<JobId, (usize, RequestContext)>);

type Row = (NewJob, Option<keys::Keyed>, Option<TorrentRow>);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Added {
    pub jobs: Vec<JobRecord>,
    pub skipped: Vec<JobRecord>,
    /// Positions of duplicates whose request options no job took; the
    /// existing job keeps its own.
    pub unapplied_contexts: Vec<usize>,
    pub not_added: Vec<usize>,
    /// Rows whose key a job already holds for the same row, each with that
    /// job; they add nothing.
    pub same_add: Vec<(usize, JobId)>,
    /// Rows left out as a repeat of an earlier row, each with that row's
    /// position, in row order.
    pub repeats: Vec<(usize, usize)>,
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

    /// Adds every job or, when one is refused, none. A job's folder is fixed
    /// now, so a later `storage.default_dir` change leaves its part where it
    /// is; a folder category sorting chose follows the category until the
    /// file is first named.
    pub async fn add_all(
        &self,
        adds: Vec<impl Into<NewJob>>,
        on_duplicate: OnDuplicate,
    ) -> Result<Added, AppError> {
        let batch = Batch {
            on_duplicate,
            start: AddStart::Queued,
            is_capture: false,
        };
        self.add_batch(adds, batch).await
    }

    pub async fn add_batch(&self, adds: Vec<impl Into<NewJob>>, batch: Batch) -> Result<Added, AppError> {
        let rows = adds.into_iter().map(|add| (add.into(), None)).collect();
        self.add_rows(rows, batch).await
    }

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
        let repeats = keys::repeats(&news);
        let rows = news.into_iter().zip(keyed).zip(torrents);
        let rows = rows
            .map(|((new, keyed), torrent)| (new, keyed, torrent))
            .enumerate();
        let rows = rows.filter(|(index, _)| !same.contains_key(index)).collect();
        let (mut records, mut extras, contexts) = self.row_records(rows).await?;
        let repeat_rows: HashSet<usize> = repeats.iter().map(|(index, _)| *index).collect();
        records.retain(|record| !is_repeat(&record.id, &extras.positions, &repeat_rows));
        records
            .iter_mut()
            .for_each(|record| record.status.state = record::begun(batch.start));
        let skipped = self.skip_duplicates(&mut records, on_duplicate, &same).await?;
        let not_added = self.leave_out_existing(&mut records, &mut extras).await?;
        self.seal_kept(&records, &contexts, &mut extras).await?;
        let unapplied_contexts = unsealed(&contexts, &extras);
        let _naming = self.core.shared.naming.lock().await;
        self.number_taken(&mut records, &extras.positions).await?;
        self.store_new(&mut records, &extras, batch.is_capture).await?;
        Ok(Added {
            jobs: records,
            skipped,
            unapplied_contexts,
            not_added,
            same_add: same.into_iter().collect(),
            repeats,
        })
    }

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

    /// Seals only once duplicates are settled, so no key is made for an add
    /// that adds nothing.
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
            let sealed = sealer
                .seal(record, record.source.context_revision, context)
                .await?;
            extras.sealed.insert(record.id, sealed);
        }
        Ok(())
    }

    /// A chosen name is stored as the resource so the server's suggestion
    /// does not replace it. Categories are checked again under the jobs lock,
    /// as one may have been removed since the settings were read.
    async fn store_new(
        &self,
        records: &mut [JobRecord],
        extras: &Extras,
        is_capture: bool,
    ) -> Result<(), AppError> {
        let shared = &self.core.shared;
        let jobs = &shared.jobs;
        for (position, record) in (jobs.next_position().await?..).zip(records.iter_mut()) {
            record.scheduling.position = position;
        }
        let held = jobs.hold().await;
        let settings = shared.settings.get();
        for record in records.iter_mut() {
            category::keep_known(record, &settings);
        }
        let mut writes = writes::new_writes(records, extras, &*jobs.clock);
        if is_capture {
            writes.push(capture::recent_write(jobs, records).await?);
        }
        held.commit(writes).await?;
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
