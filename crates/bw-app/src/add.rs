//! `job.add`: new downloads, and what happens to inputs that already have a job.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use bw_core::api::add::OnDuplicate;
use bw_core::checksum::Checksum;
use bw_core::ids::{JobId, QueueId, ResourceId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::log::LogEvent;
use bw_core::path::ConflictPolicy;
use bw_core::ports::{DomainEvent, JobRecord, ResourceRecord, SealedContext, StateWrite};
use bw_core::request::RequestContext;
use bw_core::request_rules;

use crate::contexts::FIRST_REVISION;
use crate::edit::valid_name;
use crate::engine::absolute;
use crate::request::check_connections;
use crate::{AppError, Data, Engine, fresh, history, jobs, log, name};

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
        }
    }
}

/// The jobs one add stores, besides their records.
#[derive(Default)]
struct Extras {
    /// Jobs whose name was chosen.
    named: HashSet<JobId>,
    sealed: HashMap<JobId, SealedContext>,
}

/// The positions of the adds whose context no job took, in order.
fn unsealed(contexts: &HashMap<JobId, (usize, RequestContext)>, extras: &Extras) -> Vec<usize> {
    let mut positions: Vec<usize> = contexts
        .iter()
        .filter(|(id, _)| !extras.sealed.contains_key(id))
        .map(|(_, (position, _))| *position)
        .collect();
    positions.sort_unstable();
    positions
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
}

impl Engine {
    /// Adds a job, whether or not another has the same input.
    pub async fn add(&self, add: impl Into<NewJob>) -> Result<JobRecord, AppError> {
        let mut added = self.add_all(vec![add.into()], OnDuplicate::Add).await?;
        Ok(added.jobs.remove(0))
    }

    /// Adds every job or, when one is refused, none. A job whose name
    /// another job holds in its folder is numbered, and so is one whose name
    /// a file has under `ConflictPolicy::Rename`. A job's folder is fixed now, so a
    /// later change to `storage.default_dir` leaves its part file where it is.
    pub async fn add_all(
        &self,
        adds: Vec<impl Into<NewJob>>,
        on_duplicate: OnDuplicate,
    ) -> Result<Added, AppError> {
        let _adding = self.core.adding.lock().await;
        let mut records = Vec::with_capacity(adds.len());
        let mut extras = Extras::default();
        let mut contexts = HashMap::new();
        for (index, add) in adds.into_iter().enumerate() {
            let new: NewJob = add.into();
            request_rules::check(&new.context).map_err(AppError::RequestOption)?;
            check_connections(new.max_connections).map_err(AppError::RequestOption)?;
            let context = new.context.clone();
            let (record, chosen_name) = self.record(new).await?;
            extras.named.extend(chosen_name);
            if context != RequestContext::default() {
                contexts.insert(record.id, (index, context));
            }
            records.push(record);
        }
        let skipped = if on_duplicate == OnDuplicate::Add {
            Vec::new()
        } else {
            self.settle_duplicates(&mut records, on_duplicate).await?
        };
        self.seal_kept(&records, &contexts, &mut extras).await?;
        let unapplied_contexts = unsealed(&contexts, &extras);
        let _naming = self.core.shared.naming.lock().await;
        self.number_taken(&mut records).await?;
        self.store_new(&mut records, &extras).await?;
        Ok(Added {
            jobs: records,
            skipped,
            unapplied_contexts,
        })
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
            let sealed = sealer.seal(record.id, record.context_revision, context).await?;
            extras.sealed.insert(record.id, sealed);
        }
        Ok(())
    }

    /// The job `add` asks for, without its position, and its id when the
    /// name was chosen.
    async fn record(&self, new: NewJob) -> Result<(JobRecord, Option<JobId>), AppError> {
        let (add, name) = (new.job, new.name.as_deref().map(valid_name).transpose()?);
        self.check(&add)?;
        let shared = &self.core.shared;
        let queue = self.queue(add.queue.unwrap_or(self.default_queue)).await?;
        let directory = self.folder(add.directory, queue.directory);
        let id = fresh::id(&*shared.jobs.clock, JobId::from_parts);
        let record = JobRecord {
            id,
            queue: queue.id,
            name: name.clone().unwrap_or_else(|| name::from_locator(&add.input)),
            input: add.input,
            state: State::Queued,
            directory: Some(directory),
            total_bytes: None,
            completed_bytes: 0,
            created_at: shared.jobs.clock.wall(),
            completed_at: None,
            error_message: None,
            error_detail: None,
            context_revision: FIRST_REVISION,
            disk_full: None,
            mime: None,
            has_ranges: None,
            started_at: None,
            retry_at: None,
            elapsed_seconds: 0,
            position: 0,
            checksums: new.checksums,
            mismatch_restarts: 0,
            max_connections: new.max_connections,
            ignores_content_digest: false,
            has_seen_content_digest: false,
            conflict: new.conflict.unwrap_or(shared.settings.get().conflict).into(),
        };
        Ok((record, name.map(|_| id)))
    }

    /// The folder chosen for the job, else its queue's, else `storage.default_dir`.
    fn folder(&self, chosen: Option<PathBuf>, queue: Option<PathBuf>) -> PathBuf {
        let default = || self.core.shared.settings.get().default_dir.clone();
        chosen.or(queue).unwrap_or_else(default)
    }

    /// Refuses a relative folder and an input no protocol takes.
    fn check(&self, add: &AddJob) -> Result<(), AppError> {
        if let Some(directory) = &add.directory {
            absolute(directory)?;
        }
        if self.core.shared.protocol_for_input(&add.input).is_none() {
            return Err(AppError::Unsupported(add.input.to_string()));
        }
        Ok(())
    }

    /// Drops repeats within `records`, then refuses, skips, or replaces
    /// those an existing job has; returns the jobs skipped for.
    async fn settle_duplicates(
        &self,
        records: &mut Vec<JobRecord>,
        on_duplicate: OnDuplicate,
    ) -> Result<Vec<JobRecord>, AppError> {
        let mut seen = HashSet::new();
        records.retain(|record| seen.insert(record.input.clone()));
        let mut existing: HashMap<Locator, Vec<JobRecord>> = HashMap::new();
        for job in self.core.shared.jobs.state.jobs(None).await? {
            if seen.contains(&job.input) {
                existing.entry(job.input.clone()).or_default().push(job);
            }
        }
        let matches = records.iter().filter_map(|record| existing.get(&record.input));
        let first = matches.clone().next().and_then(|jobs| jobs.first());
        match (on_duplicate, first) {
            (OnDuplicate::Error, Some(job)) => Err(AppError::Duplicate(job.id)),
            (OnDuplicate::Skip, Some(_)) => {
                let skipped = matches.filter_map(|jobs| jobs.first().cloned()).collect();
                records.retain(|record| !existing.contains_key(&record.input));
                Ok(skipped)
            }
            (OnDuplicate::Replace, Some(_)) => {
                let replaced: Vec<JobId> = matches.flatten().map(|job| job.id).collect();
                for id in replaced {
                    self.remove(id, Data::KeepFinished).await?;
                }
                Ok(Vec::new())
            }
            _ => Ok(Vec::new()),
        }
    }

    /// Stores the jobs with their sealed contexts; a chosen name is stored
    /// as the job's resource, so the server's suggestion does not replace it.
    async fn store_new(&self, records: &mut [JobRecord], extras: &Extras) -> Result<(), AppError> {
        let jobs = &self.core.shared.jobs;
        for (position, record) in (jobs.next_position().await?..).zip(records.iter_mut()) {
            record.position = position;
        }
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
                id: fresh::id(&*jobs.clock, ResourceId::from_parts),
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
        writes.push(history::started());
        jobs.commit(writes).await?;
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
