//! `job.add`: new downloads, and what happens to inputs that already have a job.

mod existing;
mod fingerprint;
mod keys;
mod preview;
mod record;
pub use preview::{PreviewRow, RowAnswer};

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use bw_core::add_key::AddKey;
use bw_core::api::add::OnDuplicate;
use bw_core::checksum::Checksum;
use bw_core::ids::{JobId, QueueId, ResourceId};
use bw_core::locator::Locator;
use bw_core::log::LogEvent;
use bw_core::path::ConflictPolicy;
use bw_core::ports::{ClockPort, DomainEvent, JobRecord, ResourceRecord, SealedContext, StateWrite};
use bw_core::request::RequestContext;

use crate::{AppError, Engine, category, fresh, history, jobs, log};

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

/// The records of an add's rows, what they store beside them, and their
/// contexts by job, each with its row's position.
type Recorded = (Vec<JobRecord>, Extras, HashMap<JobId, (usize, RequestContext)>);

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
        let _adding = self.core.adding.lock().await;
        let news = adds.into_iter().map(|add| record::checked(add.into()));
        let news = news.collect::<Result<Vec<_>, _>>()?;
        let keyed = keys::keyed(&news)?;
        let same = self.same_adds(&keyed).await?;
        let repeats = keys::repeats(&news, on_duplicate);
        let rows = news.into_iter().zip(keyed).enumerate();
        let rows = rows.filter(|(index, _)| !same.contains_key(index)).collect();
        let (mut records, mut extras, contexts) = self.row_records(rows).await?;
        let repeat = |id: &JobId| extras.positions.get(id).is_some_and(|row| repeats.contains(row));
        records.retain(|record| !repeat(&record.id));
        let skipped = if on_duplicate == OnDuplicate::Add {
            Vec::new()
        } else {
            let answered = same.values().copied().collect();
            self.settle_duplicates(&mut records, on_duplicate, &answered)
                .await?
        };
        let not_added = self.leave_out_existing(&mut records, &mut extras).await?;
        self.seal_kept(&records, &contexts, &mut extras).await?;
        let unapplied_contexts = unsealed(&contexts, &extras);
        let _naming = self.core.shared.naming.lock().await;
        self.number_taken(&mut records).await?;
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
    /// they store beside them: their chosen names, keys, and contexts.
    async fn row_records(
        &self,
        rows: Vec<(usize, (NewJob, Option<keys::Keyed>))>,
    ) -> Result<Recorded, AppError> {
        let mut records = Vec::with_capacity(rows.len());
        let mut extras = Extras::default();
        let mut contexts = HashMap::new();
        for (index, (new, keyed)) in rows {
            let context = new.context.clone();
            let (record, chosen_name) = self.record(new).await.map_err(|error| error.at_row(index))?;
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

/// The writes that store new `records`: each with its log entry, the
/// resource of a chosen name, and its sealed context.
fn new_writes(records: &[JobRecord], extras: &Extras, clock: &dyn ClockPort) -> Vec<StateWrite> {
    let mut writes: Vec<StateWrite> = records
        .iter()
        .flat_map(|record| {
            let added = log::note(record.id, record.created_at, LogEvent::Added);
            jobs::stored(record, &[]).into_iter().chain([added])
        })
        .collect();
    let chosen = records.iter().filter(|record| extras.named.contains(&record.id));
    writes.extend(chosen.map(|record| {
        StateWrite::PutResource(ResourceRecord {
            id: fresh::id(clock, ResourceId::from_parts),
            job: record.id,
            name: record.name.clone(),
            size: None,
            validator: None,
        })
    }));
    let sealed = records
        .iter()
        .filter_map(|record| extras.sealed.get(&record.id).map(|sealed| (record.id, sealed)));
    writes.extend(sealed.map(|(job, sealed)| StateWrite::PutRequestContext {
        job,
        sealed: sealed.clone(),
    }));
    let keyed = records
        .iter()
        .filter_map(|record| Some((record.id, extras.keys.get(&record.id)?)));
    writes.extend(keyed.map(|(job, keyed)| StateWrite::PutAddKey {
        job,
        key: keyed.key.clone(),
        fingerprint: keyed.fingerprint,
    }));
    writes.push(history::started());
    writes
}
