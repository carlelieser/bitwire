//! One attempt at a job: probe, find what is still missing, fetch it while
//! the checkpointer records progress, finalize (ARCHITECTURE §7.3, §7.5).

mod finish;
mod host_wait;

use std::sync::Arc;

use bw_core::checksum::{ChecksumOrigin, with_added, with_found};
use bw_core::ids::JobId;
use bw_core::job::Event;
use bw_core::ports::{JobRecord, Preallocate, Probe, ProtocolError, ProtocolPort, ResourceRecord};
use bw_core::request::{RangeRequest, RequestContext, SourceRef};
use bw_core::segment::initial;
use tokio::sync::watch;

use crate::actor::{Halt, Stop};
use crate::bandwidth::Paced;
use crate::engine::Shared;
use crate::halt::{no_adapter, protocol_failure, storage_halt};
use crate::hosts;
use crate::jobs::Change;
use crate::plan::Plan;
use crate::progress::Progress;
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
    /// The user retried the job: this attempt ignores the host's quiet period.
    pub is_quiet_waived: bool,
}

impl Attempt<'_> {
    pub async fn run(&mut self) -> Result<(), Halt> {
        let job = self.shared.jobs.get(self.id).await.map_err(|_| Halt::Gone)?;
        let (previous, source) = self.source(&job).await?;
        if let Some(plan) = self.downloaded(&job, &previous).await? {
            return self.verify_downloaded(plan, &job.checksums).await;
        }
        let protocol = self.shared.protocol_for(&job).ok_or_else(no_adapter)?;
        let probe = self.probe(&*protocol, &source).await?;
        let plan = {
            let _naming = self.shared.naming.lock().await;
            let plan = self.plan(&job, previous, &probe).await?;
            self.record(&plan).await?;
            plan
        };
        let probed = self.store_probe(&probe).await?;
        let prepared = self.prepare(plan).await?;
        let prefix = match self.start_hashing(&prepared.progress, &probed.checksums).await {
            Ok(prefix) => prefix,
            Err(halt) => return Err(self.release(&prepared, halt).await),
        };
        // Held past the transfer, which asks the limiter whether it waited.
        let paced: Arc<dyn ProtocolPort> =
            Arc::new(Paced::new(&self.shared.bandwidth, (self.id, job.queue), protocol));
        if let Err(halt) = self.transfer(Arc::clone(&paced), source, &prepared).await {
            prefix.abort();
            return Err(halt);
        }
        self.finish(&prepared, prefix).await
    }

    /// Stores what the probe found and moves the job to `Active`. After a
    /// mismatch restart, the checksums the file failed stay.
    async fn store_probe(&self, probe: &Probe) -> Result<JobRecord, Halt> {
        let change = Change {
            event: Event::ProbeSucceeded,
            command: "probe",
            edit: |job: &mut JobRecord| {
                job.mime = probe.mime.as_ref().map(ToString::to_string);
                job.has_ranges = Some(probe.has_ranges);
                job.checksums = if job.mismatch_restarts == 0 {
                    with_found(&job.checksums, &probe.digests, ChecksumOrigin::Header)
                } else {
                    with_added(&job.checksums, &probe.digests)
                };
            },
            extra: Vec::new(),
        };
        let jobs = &self.shared.jobs;
        jobs.apply_change(self.id, change).await.map_err(|_| Halt::Gone)
    }

    /// Probes once the host's quiet period is over, waiting in `Waiting`
    /// until then. A `Retry-After` reply quiets the host for every job.
    async fn probe(&mut self, protocol: &dyn ProtocolPort, source: &SourceRef) -> Result<Probe, Halt> {
        let (caps, clock) = (&self.shared.caps, &*self.shared.jobs.clock);
        let quiet = hosts::key(&source.locator).map(|host| caps.quiet(&host));
        if let Some(quiet) = quiet.as_ref().filter(|_| !self.is_quiet_waived) {
            self.wait_for_host(quiet).await?;
        }
        let (context, options) = (
            RequestContext::default(),
            self.shared.settings.get().request_options(),
        );
        let probe = self
            .until_stopped(protocol.probe(source, &context, options))
            .await?;
        if let (Err(ProtocolError::Failed(failure)), Some(quiet)) = (&probe, &quiet) {
            let backoff = Backoff::from(&*self.shared.settings.get());
            quiet.hold_back(failure, clock.now(), &backoff);
        }
        probe.map_err(protocol_failure)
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
            options: self.shared.settings.get().request_options(),
            clock: Arc::clone(&self.shared.jobs.clock),
        };
        let now = self.shared.jobs.clock.now();
        let mut connections = Connections::new(fetch, &limits, now);
        connections.start(initial(&missing, limits.start, limits.min_segment), now);
        let (outcome, settled) = self.run_connections(connections).await;
        // A count learned under a limit says nothing about the host.
        if let Some(host) = host.filter(|_| !self.shared.bandwidth.has_waited(self.id)) {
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
        let caps = self.shared.caps.for_host(server.as_deref());
        Limits {
            start: learned.unwrap_or(max).min(max),
            max,
            min_segment: settings.min_segment,
            tuning: settings.tuning,
            stall_after: settings.stall_after,
            caps: if self.is_quiet_waived {
                caps.ignoring_quiet()
            } else {
                caps
            },
            backoff: Backoff::from(&*settings),
            clock: Arc::clone(&self.shared.jobs.clock),
            net_env: Arc::clone(&self.shared.net_env),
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
