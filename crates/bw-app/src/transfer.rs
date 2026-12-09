//! One attempt at a job: probe, find what is still missing, fetch it while
//! the checkpointer records progress, finalize (ARCHITECTURE §7.3, §7.5).

use std::ops::Range;
use std::sync::Arc;

use bw_core::ids::JobId;
use bw_core::job::{Event, JobErrorKind};
use bw_core::path::ConflictPolicy;
use bw_core::ports::{AdapterFailure, ByteStream, ProtocolPort, ResourceRecord, Retry};
use bw_core::request::{RangeRequest, RequestContext, SourceRef};
use tokio::sync::watch;

use crate::actor::{Halt, Stop};
use crate::engine::Shared;
use crate::halt::{app_failure, no_adapter, protocol_failure, storage_halt};
use crate::plan::Plan;
use crate::progress::{Coverage, Progress};

/// A plan with its part file open and its progress tracked.
struct Prepared {
    resource: ResourceRecord,
    progress: Arc<Progress>,
    /// Bytes on disk when the attempt began, to tell whether it progressed.
    initial_bytes: u64,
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
        let plan = self.plan(&job, previous, &probe).await?;
        self.record(&plan).await?;
        self.shared
            .jobs
            .apply(self.id, Event::ProbeSucceeded, "probe")
            .await
            .map_err(|_| Halt::Gone)?;
        let prepared = self.prepare(plan).await?;
        self.transfer(&*protocol, &source, &prepared).await?;
        self.finish(&prepared).await
    }

    /// Opens the part file and tracks it; a fresh start first drops stale bytes.
    async fn prepare(&self, plan: Plan) -> Result<Prepared, Halt> {
        let storage = &self.shared.storage;
        let initial_bytes = plan.coverage.completed_bytes();
        if initial_bytes == 0 {
            let stale = storage.prepare(&plan.target, None).await.map_err(storage_halt)?;
            storage.discard(stale).await.map_err(storage_halt)?;
        }
        let part = storage
            .prepare(&plan.target, plan.resource.size)
            .await
            .map_err(storage_halt)?;
        let now = self.shared.jobs.clock.now();
        let progress = Arc::new(Progress::new(self.id, plan.resource.id, part, plan.coverage, now));
        self.shared.checkpointer.track(Arc::clone(&progress));
        Ok(Prepared {
            resource: plan.resource,
            progress,
            initial_bytes,
        })
    }

    /// Fetches every missing range in turn; on a halt, releases the part.
    async fn transfer(
        &mut self,
        protocol: &dyn ProtocolPort,
        source: &SourceRef,
        prepared: &Prepared,
    ) -> Result<(), Halt> {
        let open_end = prepared.resource.size.unwrap_or(RangeRequest::OPEN_END);
        for range in prepared.progress.coverage().missing(open_end) {
            if let Err(halt) = self.fetch(protocol, source, prepared, range).await {
                return Err(self.release(prepared, halt).await);
            }
        }
        Ok(())
    }

    async fn fetch(
        &mut self,
        protocol: &dyn ProtocolPort,
        source: &SourceRef,
        prepared: &Prepared,
        range: Range<u64>,
    ) -> Result<(), Halt> {
        let request = RangeRequest {
            source: source.clone(),
            context: RequestContext::default(),
            range: range.clone(),
            validator: (range.start > 0)
                .then(|| prepared.resource.validator.clone())
                .flatten(),
        };
        let stream = self.until_stopped(protocol.open(request)).await?;
        let stream = stream.map_err(protocol_failure)?;
        self.copy(&prepared.progress, stream, range.start).await
    }

    /// Writes the stream from `start` until it ends, a stop, or a failure.
    async fn copy(
        &mut self,
        progress: &Progress,
        mut stream: Box<dyn ByteStream>,
        start: u64,
    ) -> Result<(), Halt> {
        let mut position = start;
        loop {
            let chunk = tokio::select! {
                biased;
                stop = stopped(self.stop) => return Err(Halt::Stopped(stop)),
                chunk = stream.next_chunk() => chunk,
            };
            let Some(bytes) = chunk.map_err(protocol_failure)? else {
                return Ok(());
            };
            let length = bytes.len() as u64;
            self.shared
                .storage
                .write_at(&progress.part, position, bytes)
                .await
                .map_err(storage_halt)?;
            position += length;
            progress.wrote(start..position);
            if let Some(error) = progress.failure() {
                return Err(storage_halt(error));
            }
        }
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
