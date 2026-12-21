//! `job.add`: new downloads, and what happens to inputs that already have a job.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use bw_core::api::add::OnDuplicate;
use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::{DomainEvent, JobRecord, StateWrite};

use crate::engine::absolute;
use crate::{AppError, Data, Engine, fresh, history, name};

/// A new download.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddJob {
    pub input: Locator,
    /// Absolute folder; `None` uses the queue's, else `storage.default_dir`.
    pub directory: Option<PathBuf>,
    /// `None` adds to the default queue.
    pub queue: Option<QueueId>,
}

/// What `Engine::add_all` did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Added {
    pub jobs: Vec<JobRecord>,
    /// Existing jobs `OnDuplicate::Skip` left in place of an input.
    pub skipped: Vec<JobRecord>,
}

impl Engine {
    /// Adds a job, whether or not another has the same input.
    pub async fn add(&self, add: AddJob) -> Result<JobRecord, AppError> {
        let mut added = self.add_all(vec![add], OnDuplicate::Add).await?;
        Ok(added.jobs.remove(0))
    }

    /// Adds every job or, when one is refused, none. A job whose name is
    /// taken in its folder is numbered. A job's folder is fixed now, so a
    /// later change to `storage.default_dir` leaves its part file where it is.
    pub async fn add_all(&self, adds: Vec<AddJob>, on_duplicate: OnDuplicate) -> Result<Added, AppError> {
        let _adding = self.core.adding.lock().await;
        let mut records = Vec::with_capacity(adds.len());
        for add in adds {
            records.push(self.record(add).await?);
        }
        let skipped = if on_duplicate == OnDuplicate::Add {
            Vec::new()
        } else {
            self.settle_duplicates(&mut records, on_duplicate).await?
        };
        let _naming = self.core.shared.naming.lock().await;
        self.number_taken(&mut records).await?;
        self.store_new(&mut records).await?;
        Ok(Added {
            jobs: records,
            skipped,
        })
    }

    /// The job `add` asks for, without its position.
    async fn record(&self, add: AddJob) -> Result<JobRecord, AppError> {
        if let Some(directory) = &add.directory {
            absolute(directory)?;
        }
        let shared = &self.core.shared;
        if shared.protocol_for_input(&add.input).is_none() {
            return Err(AppError::Unsupported(add.input.to_string()));
        }
        let queue = self.queue(add.queue.unwrap_or(self.default_queue)).await?;
        let directory = add
            .directory
            .or(queue.directory)
            .unwrap_or_else(|| shared.settings.get().default_dir.clone());
        Ok(JobRecord {
            id: fresh::id(&*shared.jobs.clock, JobId::from_parts),
            queue: queue.id,
            name: name::from_locator(&add.input),
            input: add.input,
            state: State::Queued,
            directory: Some(directory),
            total_bytes: None,
            completed_bytes: 0,
            created_at: shared.jobs.clock.wall(),
            completed_at: None,
            error_message: None,
            disk_full: None,
            mime: None,
            has_ranges: None,
            started_at: None,
            retry_at: None,
            elapsed_seconds: 0,
            position: 0,
            checksums: Vec::new(),
        })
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

    async fn store_new(&self, records: &mut [JobRecord]) -> Result<(), AppError> {
        let jobs = &self.core.shared.jobs;
        for (position, record) in (jobs.next_position().await?..).zip(records.iter_mut()) {
            record.position = position;
        }
        let mut writes: Vec<StateWrite> = records.iter().cloned().map(StateWrite::put_job).collect();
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
