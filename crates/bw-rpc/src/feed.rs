//! One `events.subscribe` subscription: domain events turned into
//! notifications, with progress coalesced per tick (ARCHITECTURE §9.4).

use std::collections::{BTreeMap, HashSet};
use std::time::Duration;

use bw_app::Engine;
use bw_core::api::Request;
use bw_core::api::events::{
    JobEvent, JobProgress, JobRemovedEvent, JobStateEvent, JobUpdatedEvent, LimitsEvent, ProgressEvent,
    ResyncEvent,
};
use bw_core::api::job::{JobErrorView, JobView};
use bw_core::api::plugin::PluginChangedEvent;
use bw_core::api::queue::QueueChangedEvent;
use bw_core::api::settings::SettingsChangedEvent;
use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::ports::DomainEvent;
use serde::Serialize;
use tokio::sync::{broadcast, mpsc};
use tokio::time::MissedTickBehavior;

use crate::queues;

pub const PROGRESS_TICK: Duration = Duration::from_millis(250);

/// The connection hung up; the subscription ends.
struct Closed;

pub struct Feed {
    pub engine: Engine,
    /// Event names to deliver; every one when `None`.
    pub kinds: Option<HashSet<String>>,
    pub outbound: mpsc::Sender<Vec<u8>>,
    /// A notification past it is sent as `events.resync`.
    pub max_message_bytes: usize,
}

struct Delivery {
    feed: Feed,
    seq: u64,
    progress: BTreeMap<JobId, JobProgress>,
}

impl Feed {
    pub async fn run(self, mut events: broadcast::Receiver<DomainEvent>) {
        let mut delivery = Delivery {
            feed: self,
            seq: 0,
            progress: BTreeMap::new(),
        };
        let mut tick = tokio::time::interval(PROGRESS_TICK);
        tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            let outcome = tokio::select! {
                received = events.recv() => match received {
                    Ok(event) => delivery.deliver(event).await,
                    Err(broadcast::error::RecvError::Lagged(_)) => delivery.resync().await,
                    Err(broadcast::error::RecvError::Closed) => return,
                },
                _ = tick.tick() => delivery.flush_progress().await,
            };
            if outcome.is_err() {
                return;
            }
        }
    }
}

impl Delivery {
    async fn deliver(&mut self, event: DomainEvent) -> Result<(), Closed> {
        match event {
            DomainEvent::JobProgress {
                job,
                completed_bytes,
                total_bytes,
                bytes_per_second,
                connections,
                verified_bytes,
            } => {
                let progress = JobProgress {
                    id: job.to_string(),
                    completed_bytes,
                    total_bytes,
                    bytes_per_second,
                    connections,
                    verified_bytes,
                };
                self.progress.insert(job, progress);
                Ok(())
            }
            DomainEvent::JobAdded { job, .. } => self.send_job("job.added", job).await,
            DomainEvent::JobUpdated { job, has_moved } => self.send_updated(job, has_moved).await,
            DomainEvent::JobRemoved { job } => {
                self.progress.remove(&job);
                let id = job.to_string();
                self.send("job.removed", |seq| JobRemovedEvent { seq, id }).await
            }
            DomainEvent::JobState {
                job,
                name,
                previous,
                current,
                error,
                ..
            } => self.send_state(job, name, previous, current, error).await,
            DomainEvent::QueueChanged { queue } => self.send_queue(queue, true).await,
            DomainEvent::QueueRemoved { queue } => self.send_queue(queue, false).await,
            DomainEvent::SettingsChanged => self.send_settings().await,
            DomainEvent::LimitsChanged => self.send_limits().await,
            DomainEvent::PluginChanged { plugin, change } => {
                let id = plugin.to_string();
                self.send("plugin.changed", |seq| PluginChangedEvent { seq, id, change })
                    .await
            }
        }
    }

    async fn send_settings(&mut self) -> Result<(), Closed> {
        let settings = self.feed.engine.settings();
        self.send("settings.changed", |seq| SettingsChangedEvent { seq, settings })
            .await
    }

    /// The engine's limits in effect when the event is sent.
    async fn send_limits(&mut self) -> Result<(), Closed> {
        let download = self.feed.engine.download_limit();
        self.send("engine.limits", |seq| LimitsEvent { seq, download })
            .await
    }

    /// The queue as it is now, or none once it is removed.
    async fn send_queue(&mut self, id: QueueId, is_present: bool) -> Result<(), Closed> {
        let engine = &self.feed.engine;
        let queue = if is_present {
            let Ok(record) = engine.queue(id).await else {
                return Ok(());
            };
            Some(queues::view(&record, engine.default_queue()))
        } else {
            None
        };
        let id = id.to_string();
        self.send("queue.changed", |seq| QueueChangedEvent { seq, id, queue })
            .await
    }

    /// The change as it happened, with the job as it is now (none once it
    /// is gone).
    async fn send_state(
        &mut self,
        job: JobId,
        name: String,
        previous: State,
        current: State,
        error: Option<JobErrorView>,
    ) -> Result<(), Closed> {
        let view = self.view(job).await;
        let event = |seq| JobStateEvent {
            seq,
            id: job.to_string(),
            name,
            previous: previous.into(),
            current: current.into(),
            error,
            job: view,
        };
        self.send("job.state", event).await
    }

    async fn send_job(&mut self, method: &str, job: JobId) -> Result<(), Closed> {
        let Some(view) = self.view(job).await else {
            return Ok(());
        };
        self.send(method, |seq| JobEvent { seq, job: view }).await
    }

    async fn send_updated(&mut self, job: JobId, has_moved: bool) -> Result<(), Closed> {
        let Some(view) = self.view(job).await else {
            return Ok(());
        };
        let event = |seq| JobUpdatedEvent {
            seq,
            job: view,
            has_moved,
        };
        self.send("job.updated", event).await
    }

    /// The job as it is now; `None` once it is gone.
    async fn view(&self, job: JobId) -> Option<JobView> {
        let record = self.feed.engine.job(job).await.ok()?;
        Some(crate::jobs::job_view(&self.feed.engine, &record))
    }

    async fn flush_progress(&mut self) -> Result<(), Closed> {
        if self.progress.is_empty() {
            return Ok(());
        }
        let jobs = std::mem::take(&mut self.progress).into_values().collect();
        self.send("job.progress", |seq| ProgressEvent { seq, jobs }).await
    }

    async fn resync(&mut self) -> Result<(), Closed> {
        self.progress.clear();
        self.send("events.resync", |seq| ResyncEvent { seq }).await
    }

    /// Sends one notification; `seq` counts only those this subscriber receives.
    async fn send<T: Serialize>(&mut self, method: &str, event: impl FnOnce(u64) -> T) -> Result<(), Closed> {
        let is_wanted = method == "events.resync"
            || self
                .feed
                .kinds
                .as_ref()
                .is_none_or(|kinds| kinds.contains(method));
        if !is_wanted {
            return Ok(());
        }
        self.seq += 1;
        let params = serde_json::to_value(event(self.seq)).map_err(|_| Closed)?;
        let mut bytes = notification(method, params)?;
        if bytes.len() > self.feed.max_message_bytes {
            self.progress.clear();
            let resync = serde_json::to_value(ResyncEvent { seq: self.seq }).map_err(|_| Closed)?;
            bytes = notification("events.resync", resync)?;
        }
        self.feed.outbound.send(bytes).await.map_err(|_| Closed)
    }
}

/// One notification as a message.
fn notification(method: &str, params: serde_json::Value) -> Result<Vec<u8>, Closed> {
    let notification = Request {
        jsonrpc: "2.0".to_owned(),
        id: None,
        method: method.to_owned(),
        params,
    };
    serde_json::to_vec(&notification).map_err(|_| Closed)
}
