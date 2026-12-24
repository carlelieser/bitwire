//! Queues (F-3.1): created, changed, paused, and removed while the engine
//! runs. The default queue always exists and cannot be removed.

use std::collections::HashMap;
use std::path::PathBuf;

use bw_core::ids::{JobId, QueueId};
use bw_core::job::{Event, PauseReason, ResumeScope, State};
use bw_core::limit_rules::{LimitField, checked_rate};
use bw_core::ports::{DomainEvent, JobRecord, QueueRecord, StateWrite};
use bw_core::text_bounds::{self, JobText};

use crate::actor::Stop;
use crate::bulk::{Bulk, Skip, Skipped};
use crate::jobs::Placement;
use crate::{AppError, Engine, fresh};

const MAX_ACTIVE: std::ops::RangeInclusive<u16> = 1..=32;
const MAX_NAME_CHARS: usize = 64;

/// What `Engine::create_queue` makes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewQueue {
    pub name: String,
    pub max_active: u16,
    /// Absolute folder for its jobs; `None` uses `storage.default_dir`.
    pub directory: Option<PathBuf>,
    /// Bytes per second; `None` is unlimited.
    pub download_limit: Option<u64>,
}

/// What `Engine::update_queue` changes; `None` keeps a field.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QueueChange {
    pub name: Option<String>,
    pub max_active: Option<u16>,
    /// `Some(None)` clears the folder.
    pub directory: Option<Option<PathBuf>>,
    /// `Some(None)` removes the limit.
    pub download_limit: Option<Option<u64>>,
}

impl Engine {
    pub fn default_queue(&self) -> QueueId {
        self.default_queue
    }

    /// The default queue first, then the others in their order.
    pub async fn queues(&self) -> Result<Vec<QueueRecord>, AppError> {
        let mut queues = self.core.shared.jobs.state.queues().await?;
        queues.sort_by_key(|queue| queue.id != self.default_queue);
        Ok(queues)
    }

    pub async fn queue(&self, id: QueueId) -> Result<QueueRecord, AppError> {
        let queues = self.core.shared.jobs.state.queues().await?;
        queues
            .into_iter()
            .find(|queue| queue.id == id)
            .ok_or(AppError::UnknownQueue(id))
    }

    /// Creates a queue, listed after the others.
    pub async fn create_queue(&self, new: NewQueue) -> Result<QueueRecord, AppError> {
        let _guard = self.core.shared.queues.lock().await;
        let jobs = &self.core.shared.jobs;
        let queue = QueueRecord {
            id: fresh::id(&*jobs.clock, QueueId::from_parts),
            name: String::new(),
            max_active: 1,
            directory: None,
            is_paused: false,
            position: self.next_position().await?,
            download_limit: None,
        };
        let change = QueueChange {
            name: Some(new.name),
            max_active: Some(new.max_active),
            directory: Some(new.directory),
            download_limit: Some(new.download_limit),
        };
        self.store_queue(queue, change).await
    }

    pub async fn update_queue(&self, id: QueueId, change: QueueChange) -> Result<QueueRecord, AppError> {
        let _guard = self.core.shared.queues.lock().await;
        let queue = self.queue(id).await?;
        self.store_queue(queue, change).await
    }

    /// Moves the queue's jobs to the default queue, then deletes it.
    pub async fn remove_queue(&self, id: QueueId) -> Result<(), AppError> {
        if id == self.default_queue {
            return Err(AppError::InvalidInput(
                "the default queue cannot be removed".to_owned(),
            ));
        }
        let _guard = self.core.shared.queues.lock().await;
        self.queue(id).await?;
        let jobs = &self.core.shared.jobs;
        let members = jobs.state.jobs(Some(id)).await?;
        let ids: Vec<JobId> = members.iter().map(|job| job.id).collect();
        let to = self.default_queue;
        jobs.update_many(&ids, |job| job.queue = to, vec![StateWrite::DeleteQueue(id)])
            .await?;
        for job in ids {
            let has_moved = true;
            jobs.events.publish(DomainEvent::JobUpdated { job, has_moved });
        }
        jobs.bandwidth.forget_queue(id);
        jobs.events.publish(DomainEvent::QueueRemoved { queue: id });
        self.core.kick();
        Ok(())
    }

    /// Holds the queue and pauses its unfinished jobs with reason `queue`.
    pub async fn pause_queue(&self, id: QueueId) -> Result<QueueRecord, AppError> {
        let queue = self.set_paused(id, true).await?;
        let shared = &self.core.shared;
        for job in shared.jobs.state.jobs(Some(id)).await? {
            if !is_pausable(job.state) {
                continue;
            }
            let pause = Event::Pause(PauseReason::Queue);
            shared.jobs.apply(job.id, pause, "queue.pause").await?;
            self.core.stop(job.id, Stop::Pause);
        }
        self.core.kick();
        Ok(queue)
    }

    /// Releases the queue and queues again the jobs `queue.pause` paused.
    pub async fn resume_queue(&self, id: QueueId) -> Result<QueueRecord, AppError> {
        let queue = self.set_paused(id, false).await?;
        let shared = &self.core.shared;
        for job in shared.jobs.state.jobs(Some(id)).await? {
            let is_held = matches!(
                job.state,
                State::Paused {
                    reason: PauseReason::Queue,
                    ..
                }
            );
            if !is_held {
                continue;
            }
            let resume = Event::Resume(ResumeScope::Queue);
            shared.jobs.apply(job.id, resume, "queue.resume").await?;
        }
        self.core.kick();
        Ok(queue)
    }

    /// Moves jobs to `placement` in `queue`, each keeping its state and
    /// folder; changes none when the queue is unknown, and skips ids of
    /// no job.
    pub async fn move_jobs(
        &self,
        ids: &[JobId],
        queue: QueueId,
        placement: Placement,
    ) -> Result<Bulk<JobRecord>, AppError> {
        self.queue(queue).await?;
        self.arrange(ids, placement, Some(queue)).await
    }

    /// Moves jobs within their queues, keeping their order among themselves.
    pub async fn reorder(&self, ids: &[JobId], placement: Placement) -> Result<Bulk<JobRecord>, AppError> {
        self.arrange(ids, placement, None).await
    }

    /// The jobs `ids` names, as they now are, in that order, in one
    /// transaction whatever their number, as every position is numbered
    /// afresh.
    async fn arrange(
        &self,
        ids: &[JobId],
        placement: Placement,
        queue: Option<QueueId>,
    ) -> Result<Bulk<JobRecord>, AppError> {
        let jobs = &self.core.shared.jobs;
        let (changed, missing) = jobs.arrange(ids, placement, queue).await?;
        for changed in &changed {
            let (job, has_moved) = (changed.job.id, changed.has_moved);
            jobs.events.publish(DomainEvent::JobUpdated { job, has_moved });
        }
        self.core.kick();
        let order: HashMap<JobId, usize> = ids.iter().enumerate().map(|(index, id)| (*id, index)).collect();
        let mut named: Vec<(usize, JobRecord)> = changed
            .into_iter()
            .filter_map(|changed| order.get(&changed.job.id).map(|index| (*index, changed.job)))
            .collect();
        named.sort_by_key(|(index, _)| *index);
        let gone = |job| Skipped {
            job,
            reason: Skip::Gone,
        };
        Ok(Bulk {
            done: named.into_iter().map(|(_, job)| job).collect(),
            skipped: missing.into_iter().map(gone).collect(),
        })
    }

    async fn set_paused(&self, id: QueueId, is_paused: bool) -> Result<QueueRecord, AppError> {
        let _guard = self.core.shared.queues.lock().await;
        let queue = QueueRecord {
            is_paused,
            ..self.queue(id).await?
        };
        self.commit_queue(queue).await
    }

    async fn store_queue(
        &self,
        mut queue: QueueRecord,
        change: QueueChange,
    ) -> Result<QueueRecord, AppError> {
        if let Some(name) = change.name {
            queue.name = self.free_name(queue.id, &name).await?;
        }
        if let Some(count) = change.max_active {
            queue.max_active = slots(count)?;
        }
        if let Some(directory) = change.directory {
            queue.directory = directory.map(folder).transpose()?;
        }
        if let Some(limit) = change.download_limit {
            let checked = limit.map(|limit| checked_rate(limit, LimitField::DownloadLimit));
            queue.download_limit = checked.transpose()?;
        }
        self.commit_queue(queue).await
    }

    async fn commit_queue(&self, queue: QueueRecord) -> Result<QueueRecord, AppError> {
        let jobs = &self.core.shared.jobs;
        jobs.commit(vec![StateWrite::PutQueue(queue.clone())]).await?;
        let bandwidth = &self.core.shared.jobs.bandwidth;
        bandwidth.set_queue(queue.id, queue.download_limit);
        jobs.events.publish(DomainEvent::QueueChanged { queue: queue.id });
        self.core.kick();
        Ok(queue)
    }

    /// `name` trimmed, if no other queue has it, ignoring case.
    async fn free_name(&self, id: QueueId, name: &str) -> Result<String, AppError> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > MAX_NAME_CHARS {
            let reason = format!("a queue name has 1 to {MAX_NAME_CHARS} characters");
            return Err(AppError::InvalidInput(reason));
        }
        let queues = self.core.shared.jobs.state.queues().await?;
        let is_taken = queues
            .iter()
            .any(|queue| queue.id != id && queue.name.to_lowercase() == name.to_lowercase());
        if is_taken {
            return Err(AppError::InvalidInput(format!("a queue named {name} exists")));
        }
        Ok(name.to_owned())
    }
}

fn is_pausable(state: State) -> bool {
    !state.is_terminal() && !matches!(state, State::Paused { .. })
}

fn slots(count: u16) -> Result<u16, AppError> {
    if MAX_ACTIVE.contains(&count) {
        return Ok(count);
    }
    let (low, high) = (MAX_ACTIVE.start(), MAX_ACTIVE.end());
    Err(AppError::InvalidInput(format!(
        "a queue runs {low} to {high} jobs at once"
    )))
}

fn folder(directory: PathBuf) -> Result<PathBuf, AppError> {
    let text = directory.display().to_string();
    text_bounds::check(JobText::Directory, &text).map_err(AppError::TooLong)?;
    if directory.is_absolute() {
        return Ok(directory);
    }
    Err(AppError::InvalidInput(format!(
        "folder {} is not absolute",
        directory.display()
    )))
}
