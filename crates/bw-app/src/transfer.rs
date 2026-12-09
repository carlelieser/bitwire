//! One attempt at a job: probe, decide where to resume, copy the bytes with
//! checkpoints, finalize (ARCHITECTURE §7.3, §7.5).

use std::time::Instant;

use bw_core::ids::{JobId, ResourceId, SourceId};
use bw_core::job::{Event, JobErrorKind};
use bw_core::path::{ConflictPolicy, PartHandle, TargetPath};
use bw_core::ports::{
    AdapterFailure, ByteStream, DomainEvent, Probe, ProtocolError, Retry, StateWrite, StorageError,
};
use bw_core::ports::{JobRecord, ProtocolPort, ResourceRecord, StorageErrorKind};
use bw_core::request::{RangeRequest, RequestContext, SourceRef};
use tokio::sync::watch;

use crate::actor::{Halt, Stop};
use crate::engine::Shared;
use crate::{AppError, fresh, name};

/// What this attempt downloads and where.
struct Plan {
    resource: ResourceRecord,
    target: TargetPath,
    /// The first byte still missing; earlier bytes are on disk.
    start: u64,
}

/// What a previous attempt left: the resource as stored, and its id.
struct Previous {
    resource: Option<ResourceRecord>,
    id: ResourceId,
}

/// A plan with its part file open.
struct Prepared {
    plan: Plan,
    part: PartHandle,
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
        let stored = self
            .shared
            .jobs
            .state
            .resources(self.id)
            .await
            .map_err(state_failure)?;
        let clock = &*self.shared.jobs.clock;
        let resource = stored.into_iter().next();
        let id = resource.as_ref().map_or_else(
            || fresh::id(clock, ResourceId::from_parts),
            |resource| resource.id,
        );
        let source = SourceRef {
            id: fresh::id(clock, SourceId::from_parts),
            resource: id,
            locator: job.input.clone(),
            state: None,
        };
        let probe = self
            .until_stopped(protocol.probe(&source, &RequestContext::default()))
            .await?;
        let probe = probe.map_err(protocol_failure)?;
        let plan = self.plan(&job, Previous { resource, id }, &probe)?;
        self.record(&plan).await?;
        self.shared
            .jobs
            .apply(self.id, Event::ProbeSucceeded, "probe")
            .await
            .map_err(|_| Halt::Gone)?;
        let prepared = self.prepare(plan).await?;
        let position = self.transfer(&*protocol, source, &prepared).await?;
        self.finish(&prepared, position).await
    }

    fn plan(&self, job: &JobRecord, previous: Previous, probe: &Probe) -> Result<Plan, Halt> {
        let Previous { resource: stored, id } = previous;
        let is_unchanged = stored.as_ref().is_some_and(|stored| {
            stored.validator.is_some() && stored.validator == probe.validator && stored.size == probe.size
        });
        let can_resume = is_unchanged && probe.has_ranges;
        let start = if can_resume {
            job.completed_bytes.min(probe.size.unwrap_or(u64::MAX))
        } else {
            0
        };
        let file_name = stored
            .map(|stored| stored.name)
            .unwrap_or_else(|| name::file_name(probe.suggested_name.as_deref().unwrap_or(&job.name)));
        let target = self.shared.target(job, &file_name).map_err(invalid_target)?;
        let resource = ResourceRecord {
            id,
            job: self.id,
            name: file_name,
            size: probe.size,
            validator: probe.validator.clone(),
        };
        Ok(Plan {
            resource,
            target,
            start,
        })
    }

    async fn record(&self, plan: &Plan) -> Result<(), Halt> {
        let resource = plan.resource.clone();
        let update = |job: &mut JobRecord| {
            job.name.clone_from(&resource.name);
            job.total_bytes = resource.size;
            job.completed_bytes = plan.start;
        };
        let writes = vec![StateWrite::PutResource(plan.resource.clone())];
        self.shared
            .jobs
            .update(self.id, update, writes)
            .await
            .map_err(app_failure)?;
        Ok(())
    }

    /// Opens the part file; a restart from zero first drops stale bytes.
    async fn prepare(&self, plan: Plan) -> Result<Prepared, Halt> {
        let storage = &self.shared.storage;
        if plan.start == 0 {
            let stale = storage.prepare(&plan.target, None).await.map_err(storage_halt)?;
            storage.discard(stale).await.map_err(storage_halt)?;
        }
        let part = storage
            .prepare(&plan.target, plan.resource.size)
            .await
            .map_err(storage_halt)?;
        Ok(Prepared { plan, part })
    }

    /// Copies from `plan.start` to the end; on a halt, checkpoints and then
    /// closes or discards the part.
    async fn transfer(
        &mut self,
        protocol: &dyn ProtocolPort,
        source: SourceRef,
        prepared: &Prepared,
    ) -> Result<u64, Halt> {
        let Prepared { plan, part } = prepared;
        if plan.resource.size == Some(plan.start) {
            return Ok(plan.start);
        }
        let request = RangeRequest {
            source,
            context: RequestContext::default(),
            range: plan.start..plan.resource.size.unwrap_or(RangeRequest::OPEN_END),
            validator: (plan.start > 0)
                .then(|| plan.resource.validator.clone())
                .flatten(),
        };
        let opened = self.until_stopped(protocol.open(request)).await;
        let copied = match opened {
            Ok(Ok(stream)) => self.copy(*part, stream, plan.start).await,
            Ok(Err(error)) => (plan.start, Some(protocol_failure(error))),
            Err(halt) => (plan.start, Some(halt)),
        };
        match copied {
            (position, None) => Ok(position),
            (position, Some(halt)) => Err(self.release(prepared, position, halt).await),
        }
    }

    /// Returns where the copy stopped, and why if it stopped early.
    async fn copy(
        &mut self,
        part: PartHandle,
        mut stream: Box<dyn ByteStream>,
        start: u64,
    ) -> (u64, Option<Halt>) {
        let mut position = start;
        let mut checkpoint = Checkpoint::new(self.shared.jobs.clock.now(), start);
        loop {
            let chunk = tokio::select! {
                biased;
                stop = stopped(self.stop) => return (position, Some(Halt::Stopped(stop))),
                chunk = stream.next_chunk() => chunk,
            };
            let bytes = match chunk {
                Ok(Some(bytes)) => bytes,
                Ok(None) => return (position, None),
                Err(error) => return (position, Some(protocol_failure(error))),
            };
            let length = bytes.len() as u64;
            if let Err(error) = self.shared.storage.write_at(&part, position, bytes).await {
                return (position, Some(storage_halt(error)));
            }
            position += length;
            if let Err(halt) = self.checkpoint_if_due(part, position, &mut checkpoint).await {
                return (position, Some(halt));
            }
        }
    }

    async fn checkpoint_if_due(
        &self,
        part: PartHandle,
        position: u64,
        last: &mut Checkpoint,
    ) -> Result<(), Halt> {
        let now = self.shared.jobs.clock.now();
        let elapsed = now.saturating_duration_since(last.at);
        if elapsed < self.shared.settings.checkpoint_interval {
            return Ok(());
        }
        let rate = (position - last.position).saturating_mul(1_000)
            / u64::try_from(elapsed.as_millis().max(1)).unwrap_or(u64::MAX);
        self.save_progress(part, position, rate).await?;
        *last = Checkpoint::new(now, position);
        Ok(())
    }

    /// Syncs the part before recording progress, so the record never claims
    /// bytes the disk does not hold (NFR-R1).
    async fn save_progress(
        &self,
        part: PartHandle,
        position: u64,
        bytes_per_second: u64,
    ) -> Result<(), Halt> {
        self.shared.storage.flush(&part).await.map_err(storage_halt)?;
        let job = self
            .shared
            .jobs
            .update(self.id, |job| job.completed_bytes = position, Vec::new())
            .await
            .map_err(app_failure)?;
        self.shared.jobs.events.publish(DomainEvent::JobProgress {
            job: self.id,
            completed_bytes: position,
            total_bytes: job.total_bytes,
            bytes_per_second,
        });
        Ok(())
    }

    /// Keeps what was copied, then lets go of the part. Removal deletes it.
    async fn release(&self, prepared: &Prepared, position: u64, halt: Halt) -> Halt {
        let (part, start) = (prepared.part, prepared.plan.start);
        let storage = &self.shared.storage;
        if matches!(halt, Halt::Stopped(Stop::Remove)) {
            return storage.discard(part).await.map_or_else(storage_halt, |()| halt);
        }
        let saved = self.save_progress(part, position, 0).await;
        let closed = storage.close(part).await.map_err(storage_halt);
        let halt = saved.and(closed).err().unwrap_or(halt);
        match halt {
            Halt::Failure { failure, .. } => Halt::Failure {
                failure,
                has_progressed: position > start,
            },
            other => other,
        }
    }

    async fn finish(&self, prepared: &Prepared, position: u64) -> Result<(), Halt> {
        let part = prepared.part;
        if let Some(size) = prepared.plan.resource.size.filter(|&size| size != position) {
            let failure = AdapterFailure::new(
                JobErrorKind::Network,
                Retry::Transient,
                format!("got {position} of {size} bytes"),
            );
            return Err(self.release(prepared, position, Halt::from(failure)).await);
        }
        self.save_progress(part, position, 0).await?;
        let jobs = &self.shared.jobs;
        jobs.apply(self.id, Event::BytesComplete, "transfer")
            .await
            .map_err(|_| Halt::Gone)?;
        let placed = self
            .shared
            .storage
            .finalize(part, ConflictPolicy::Rename)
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
        jobs.apply(self.id, Event::Verified, "verify")
            .await
            .map_err(|_| Halt::Gone)?;
        jobs.apply(self.id, Event::StepsSucceeded, "post-process")
            .await
            .map_err(|_| Halt::Gone)?;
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

struct Checkpoint {
    at: Instant,
    position: u64,
}

impl Checkpoint {
    fn new(at: Instant, position: u64) -> Self {
        Self { at, position }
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

fn no_adapter() -> Halt {
    Halt::from(AdapterFailure::new(
        JobErrorKind::NoSource,
        Retry::Fatal,
        "no protocol adapter handles this input",
    ))
}

fn protocol_failure(error: ProtocolError) -> Halt {
    match error {
        ProtocolError::Failed(failure) => Halt::from(failure),
        ProtocolError::NeedsInput(_) => Halt::NeedsInput,
    }
}

fn storage_halt(error: StorageError) -> Halt {
    if error.kind == StorageErrorKind::NoSpace {
        return Halt::DiskFull;
    }
    Halt::from(AdapterFailure::new(
        JobErrorKind::Storage,
        Retry::Fatal,
        error.to_string(),
    ))
}

fn state_failure(error: bw_core::ports::StateError) -> Halt {
    app_failure(AppError::State(error))
}

fn app_failure(error: AppError) -> Halt {
    match error {
        AppError::UnknownJob(_) | AppError::NotAllowed { .. } => Halt::Gone,
        other => Halt::from(AdapterFailure::new(
            JobErrorKind::Storage,
            Retry::Fatal,
            other.to_string(),
        )),
    }
}

fn invalid_target(error: AppError) -> Halt {
    Halt::from(AdapterFailure::new(
        JobErrorKind::Storage,
        Retry::Fatal,
        error.to_string(),
    ))
}
