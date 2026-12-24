//! One attempt at a job: probe, find what is still missing, fetch it while
//! the checkpointer records progress, finalize (ARCHITECTURE §7.3, §7.5).

mod connections;
mod finish;
mod host_wait;
mod probe;
mod range_checks;
mod remote;

use std::sync::Arc;

use bw_core::ids::JobId;
use bw_core::path::TargetPath;
use bw_core::ports::{JobRecord, Preallocate, ResourceRecord};
use bw_core::request::{RangeRequest, SourceRef};
use bw_core::segment::initial;
use tokio::sync::watch;

use crate::actor::{Halt, Stop};
use crate::bandwidth::Paced;
use crate::caps::Claims;
use crate::engine::Shared;
use crate::gateway::Gateway;
use crate::halt::{app_failure, storage_halt};
use crate::plan::{Plan, Previous};
use crate::progress::Progress;
use crate::segmented::Connections;
use crate::{hosts, link_logins};
use remote::Remote;

/// A plan with its part file open and its progress tracked.
struct Prepared {
    resource: ResourceRecord,
    progress: Arc<Progress>,
    /// Bytes on disk when the attempt began, to tell whether it progressed.
    initial_bytes: u64,
    /// Whether the source serves ranges of a known size, so several
    /// connections can share the work.
    can_split: bool,
    /// Where the part goes once it is verified.
    target: TargetPath,
    watched: Option<TargetPath>,
}

pub(crate) struct Attempt<'a> {
    pub shared: &'a Shared,
    pub id: JobId,
    pub stop: &'a mut watch::Receiver<Option<Stop>>,
    /// The user retried the job: this attempt ignores the host's quiet period.
    pub is_quiet_waived: bool,
    /// The job's claim on a connection from its probe to its first
    /// connection, so no other job takes the probe's place meanwhile.
    pub wanting: Option<Claims>,
}

impl<'a> Attempt<'a> {
    pub fn new(shared: &'a Shared, id: JobId, stop: &'a mut watch::Receiver<Option<Stop>>) -> Self {
        Self {
            shared,
            id,
            stop,
            is_quiet_waived: shared.caps.take_quiet_waiver(id),
            wanting: None,
        }
    }
}

impl Attempt<'_> {
    /// Runs the attempt, then lets the adapter forget what it kept for the
    /// attempt's source.
    pub async fn run(&mut self) -> Result<(), Halt> {
        let mut job = self.shared.jobs.get(self.id).await.map_err(|_| Halt::Gone)?;
        if job.input.has_login() {
            let moving = link_logins::move_one(self.shared, self.id);
            job = self.until_stopped(moving).await?.map_err(app_failure)?;
        }
        if let Some(protocol) = self.shared.protocol_for(&job)
            && let Some(swarm) = protocol.swarm()
        {
            return self.run_torrent(job, swarm).await;
        }
        let (previous, source) = self.source(&job).await?;
        let source_id = source.id;
        let outcome = self.fetch(&job, previous, source).await;
        self.wanting = None;
        if let Some(protocol) = self.shared.protocol_for(&job) {
            protocol.release(source_id);
        }
        outcome
    }

    async fn fetch(&mut self, job: &JobRecord, previous: Previous, source: SourceRef) -> Result<(), Halt> {
        if let Some(plan) = self.downloaded(job, &previous).await? {
            return self.verify_downloaded(plan, &job.checksums).await;
        }
        let remote = self.remote(job, source).await?;
        // The job counts in the limiter's shares from here, so the jobs
        // under its limit make room for it before it probes; held past the
        // transfer, which asks the limiter whether it waited.
        let paced = self.paced(remote.protocol.clone()).await?;
        let probe = self.probe(&remote).await?;
        let plan = {
            let _naming = self.shared.naming.lock().await;
            let plan = self.plan(job, previous, &probe).await?;
            self.record(&plan).await?;
            plan
        };
        let probed = self.store_probe(&probe, &plan).await?;
        let prepared = self.prepare(plan).await?;
        let prefix = match self.start_hashing(&prepared.progress, &probed.checksums).await {
            Ok(prefix) => prefix,
            Err(halt) => return Err(self.release(&prepared, halt).await),
        };
        if let Err(halt) = self.transfer(Arc::clone(&paced), remote, &prepared).await {
            prefix.abort();
            return Err(halt);
        }
        self.finish(&prepared, prefix).await
    }

    /// The job's protocol with its streams paced under the queue the job
    /// is in and its own limit, followed as either changes.
    async fn paced(&self, protocol: Gateway) -> Result<Arc<Paced>, Halt> {
        let paced = self.shared.jobs.paced(self.id, protocol).await;
        Ok(Arc::new(paced.map_err(|_| Halt::Gone)?))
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
        self.shared.jobs.track(Arc::clone(&progress));
        Ok(Prepared {
            resource: plan.resource,
            progress,
            initial_bytes,
            can_split: plan.can_split,
            target: plan.target,
            watched: plan.watched,
        })
    }

    /// Fetches every missing range over the job's connections; on a halt,
    /// releases the part.
    async fn transfer(&mut self, paced: Arc<Paced>, remote: Remote, prepared: &Prepared) -> Result<(), Halt> {
        let host = hosts::key(&remote.source.locator).filter(|_| prepared.can_split);
        let open_end = prepared.resource.size.unwrap_or(RangeRequest::OPEN_END);
        let missing = prepared.progress.coverage().missing(open_end);
        let (fetch, limits) = match self.fetching(paced, remote, prepared).await {
            Ok(ready) => ready,
            Err(halt) => return Err(self.release(prepared, halt).await),
        };
        let (range_checks, pace) = (Arc::clone(&fetch.range_checks), limits.pace.clone());
        let now = self.shared.jobs.clock.now();
        let mut connections = Connections::new(fetch, &limits, now);
        let count = connections.allowed();
        connections.start(initial(&missing, count, limits.min_segment), now);
        // It holds a connection now, or waits in line with a claim of its own.
        self.wanting = None;
        let watched = prepared.watched.as_ref();
        let (outcome, settled) = self.run_connections(connections, watched).await;
        // A count learned under a limit says nothing about the host.
        if let Some(host) = host.filter(|_| pace.waits() == 0) {
            hosts::remember(self.shared, &host, settled).await;
        }
        let kept = self.keep_learned(&range_checks).await;
        match outcome.and(kept) {
            Ok(()) => Ok(()),
            Err(halt) => Err(self.release(prepared, halt).await),
        }
    }

    /// Checkpoints what was written, then lets go of the part. Removal
    /// deletes it.
    async fn release(&self, prepared: &Prepared, halt: Halt) -> Halt {
        let progress = &prepared.progress;
        let (storage, checkpointer) = (&self.shared.storage, &self.shared.checkpointer);
        checkpointer.untrack(&self.shared.jobs, self.id).await;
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

    pub(crate) async fn until_stopped<T>(&mut self, work: impl Future<Output = T>) -> Result<T, Halt> {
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
