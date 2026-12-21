//! One attempt at a job: probe, find what is still missing, fetch it while
//! the checkpointer records progress, finalize (ARCHITECTURE §7.3, §7.5).

use std::sync::Arc;

use bw_core::ids::JobId;
use bw_core::job::{Event, JobErrorKind};
use bw_core::path::ConflictPolicy;
use bw_core::ports::{AdapterFailure, JobRecord, Preallocate, ProtocolPort, ResourceRecord, Retry};
use bw_core::request::{RangeRequest, RequestContext, SourceRef};
use bw_core::segment::initial;
use tokio::sync::watch;

use crate::actor::{Halt, Stop};
use crate::engine::Shared;
use crate::halt::{app_failure, no_adapter, protocol_failure, storage_halt};
use crate::hosts;
use crate::jobs::Change;
use crate::plan::Plan;
use crate::progress::{Coverage, Progress};
use crate::retry::Backoff;
use crate::segmented::{Connections, Fetch, Limits};

/// A plan with its part file open and its progress tracked.
struct Prepared {
    resource: ResourceRecord,
    progress: Arc<Progress>,
    /// Bytes on disk when the attempt began, to tell whether it progressed.
    initial_bytes: u64,
    /// Whether the source serves ranges of a known size, so several
    /// connections can share the work.
    can_split: bool,
}

pub(crate) struct Attempt<'a> {
    pub shared: &'a Shared,
    pub id: JobId,
    pub stop: &'a mut watch::Receiver<Option<Stop>>,
}

impl Attempt<'_> {
    pub async fn run(&mut self) -> Result<(), Halt> {
        let job = self.shared.jobs.get(self.id).await.map_err(|_| Halt::Gone)?;
        let protocol = self.shared.protocol_for(&job).ok_or_else(no_adapter)?;
        let (previous, source) = self.source(&job).await?;
        let probe = self
            .until_stopped(protocol.probe(&source, &RequestContext::default()))
            .await?;
        let probe = probe.map_err(protocol_failure)?;
        let plan = {
            let _naming = self.shared.naming.lock().await;
            let plan = self.plan(&job, previous, &probe).await?;
            self.record(&plan).await?;
            plan
        };
        let change = Change {
            event: Event::ProbeSucceeded,
            command: "probe",
            edit: |job: &mut JobRecord| {
                job.mime = probe.mime.as_ref().map(ToString::to_string);
                job.has_ranges = Some(probe.has_ranges);
            },
            extra: Vec::new(),
        };
        let jobs = &self.shared.jobs;
        jobs.apply_change(self.id, change).await.map_err(|_| Halt::Gone)?;
        let prepared = self.prepare(plan).await?;
        self.transfer(protocol, source, &prepared).await?;
        self.finish(&prepared).await
    }

    /// Opens the part file and tracks it; a fresh start first drops stale bytes.
    async fn prepare(&self, plan: Plan) -> Result<Prepared, Halt> {
        let storage = &self.shared.storage;
        let initial_bytes = plan.coverage.completed_bytes();
        if initial_bytes == 0 {
            let stale = storage
                .prepare(&plan.target, None, Preallocate::None)
                .await
                .map_err(storage_halt)?;
            storage.discard(stale).await.map_err(storage_halt)?;
        }
        let part = storage
            .prepare(
                &plan.target,
                plan.resource.size,
                self.shared.settings.get().preallocate,
            )
            .await
            .map_err(storage_halt)?;
        let now = self.shared.jobs.clock.now();
        let progress = Arc::new(Progress::new(self.id, plan.resource.id, part, plan.coverage, now));
        self.shared.checkpointer.track(Arc::clone(&progress));
        Ok(Prepared {
            resource: plan.resource,
            progress,
            initial_bytes,
            can_split: plan.can_split,
        })
    }

    /// Fetches every missing range over the job's connections; on a halt,
    /// releases the part.
    async fn transfer(
        &mut self,
        protocol: Arc<dyn ProtocolPort>,
        source: SourceRef,
        prepared: &Prepared,
    ) -> Result<(), Halt> {
        let host = hosts::key(&source.locator).filter(|_| prepared.can_split);
        let limits = self.limits(prepared, &source).await;
        let open_end = prepared.resource.size.unwrap_or(RangeRequest::OPEN_END);
        let missing = prepared.progress.coverage().missing(open_end);
        let fetch = Fetch {
            protocol,
            storage: Arc::clone(&self.shared.storage),
            progress: Arc::clone(&prepared.progress),
            source,
            validator: prepared.resource.validator.clone(),
            size: prepared.resource.size,
        };
        let now = self.shared.jobs.clock.now();
        let mut connections = Connections::new(fetch, &limits, now);
        connections.start(initial(&missing, limits.start, limits.min_segment), now);
        let (outcome, settled) = self.run_connections(connections).await;
        if let Some(host) = host {
            hosts::remember(self.shared, &host, settled).await;
        }
        match outcome {
            Ok(()) => Ok(()),
            Err(halt) => Err(self.release(prepared, halt).await),
        }
    }

    /// One connection unless the source serves ranges of a known size;
    /// otherwise start from what was learned about the host. Either way the
    /// connections count against the host's caps.
    async fn limits(&self, prepared: &Prepared, source: &SourceRef) -> Limits {
        let server = hosts::key(&source.locator);
        let host = server.as_deref().filter(|_| prepared.can_split);
        let settings = self.shared.settings.get();
        let max = if prepared.can_split {
            settings.connections_per_job
        } else {
            1
        };
        let learned = match host {
            Some(host) => hosts::learned_connections(self.shared, host).await,
            None => None,
        };
        Limits {
            start: learned.unwrap_or(max).min(max),
            max,
            min_segment: settings.min_segment,
            tuning: settings.tuning,
            caps: self.shared.caps.for_host(server.as_deref()),
            backoff: Backoff::from(&*settings),
            clock: Arc::clone(&self.shared.jobs.clock),
        }
    }

    /// Runs the connections until all are done, one fails, or a stop comes,
    /// sampling their speeds as it goes. Returns the count they settled on.
    async fn run_connections(&mut self, mut connections: Connections) -> (Result<(), Halt>, usize) {
        let clock = Arc::clone(&self.shared.jobs.clock);
        let every = self.shared.settings.get().tuning.sample_every;
        let mut next_sample = clock.now() + every;
        let outcome = loop {
            let wait = next_sample.saturating_duration_since(clock.now());
            tokio::select! {
                biased;
                stop = stopped(self.stop) => break Err(Halt::Stopped(stop)),
                turn = connections.next() => {
                    let Some(turn) = turn else { break Ok(()) };
                    if let Err(halt) = connections.on_turn(turn, clock.now()) {
                        break Err(halt);
                    }
                    if connections.is_finished() {
                        break Ok(());
                    }
                }
                () = clock.sleep(wait) => {
                    connections.sample(clock.now());
                    next_sample = clock.now() + every;
                    // A clock whose sleep never waits must not starve the connections.
                    tokio::task::yield_now().await;
                }
            }
        };
        let settled = connections.target();
        connections.close().await;
        (outcome, settled)
    }

    /// Checkpoints what was written, then lets go of the part. Removal
    /// deletes it.
    async fn release(&self, prepared: &Prepared, halt: Halt) -> Halt {
        let progress = &prepared.progress;
        let (storage, checkpointer) = (&self.shared.storage, &self.shared.checkpointer);
        checkpointer.untrack(self.id).await;
        if matches!(halt, Halt::Stopped(Stop::Remove)) {
            return storage
                .discard(progress.part)
                .await
                .map_or_else(storage_halt, |()| halt);
        }
        let saved = checkpointer
            .checkpoint_one(self.shared, progress)
            .await
            .map_err(storage_halt);
        let closed = storage.close(progress.part).await.map_err(storage_halt);
        match saved.and(closed).err().unwrap_or(halt) {
            Halt::Failure { failure, .. } => Halt::Failure {
                failure,
                has_progressed: progress.coverage().completed_bytes() > prepared.initial_bytes,
            },
            other => other,
        }
    }

    async fn finish(&self, prepared: &Prepared) -> Result<(), Halt> {
        let progress = &prepared.progress;
        if let Coverage::Blocks(map) = progress.coverage()
            && !map.is_complete()
        {
            let message = format!("got {} of {} bytes", map.completed_bytes(), map.size());
            let failure = AdapterFailure::new(JobErrorKind::Network, Retry::Transient, message);
            return Err(self.release(prepared, Halt::from(failure)).await);
        }
        let checkpointer = &self.shared.checkpointer;
        checkpointer.untrack(self.id).await;
        if let Err(error) = checkpointer.checkpoint_one(self.shared, progress).await {
            return Err(self.release(prepared, storage_halt(error)).await);
        }
        self.shared
            .jobs
            .apply(self.id, Event::BytesComplete, "transfer")
            .await
            .map_err(|_| Halt::Gone)?;
        self.place(progress).await
    }

    /// Moves the part into place and runs the remaining steps.
    async fn place(&self, progress: &Progress) -> Result<(), Halt> {
        let jobs = &self.shared.jobs;
        let placed = self
            .shared
            .storage
            .finalize(progress.part, ConflictPolicy::Rename)
            .await
            .map_err(storage_halt)?;
        let final_name = placed
            .as_path()
            .file_name()
            .map(|name| name.to_string_lossy().into_owned());
        if let Some(final_name) = final_name {
            jobs.update(self.id, |job| job.name = final_name, Vec::new())
                .await
                .map_err(app_failure)?;
        }
        for (event, step) in [
            (Event::Verified, "verify"),
            (Event::StepsSucceeded, "post-process"),
        ] {
            jobs.apply(self.id, event, step).await.map_err(|_| Halt::Gone)?;
        }
        Ok(())
    }

    async fn until_stopped<T>(&mut self, work: impl Future<Output = T>) -> Result<T, Halt> {
        tokio::select! {
            biased;
            stop = stopped(self.stop) => Err(Halt::Stopped(stop)),
            output = work => Ok(output),
        }
    }
}

/// Completes once a stop is requested. A dropped sender never stops the job.
pub(crate) async fn stopped(stop: &mut watch::Receiver<Option<Stop>>) -> Stop {
    loop {
        if let Some(requested) = *stop.borrow_and_update() {
            return requested;
        }
        if stop.changed().await.is_err() {
            std::future::pending::<()>().await;
        }
    }
}
