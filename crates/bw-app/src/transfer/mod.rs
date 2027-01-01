mod connections;
mod finish;
mod host_wait;
mod marks;
mod mismatch;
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

struct Prepared {
    resource: ResourceRecord,
    progress: Arc<Progress>,
    initial_bytes: u64,
    /// Whether the source serves ranges of a known size, so several
    /// connections can share the work.
    can_split: bool,
    target: TargetPath,
    watched: Option<TargetPath>,
    origin: bw_core::ports::OriginMark,
}

pub(crate) struct Attempt<'a> {
    pub shared: &'a Shared,
    pub id: JobId,
    pub stop: &'a mut watch::Receiver<Option<Stop>>,
    pub is_quiet_waived: bool,
    /// Held from the probe to the first connection, so no other job takes the
    /// probe's place meanwhile.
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
    pub async fn run(&mut self) -> Result<(), Halt> {
        self.while_marked().await?;
        let mut job = self.shared.jobs.get(self.id).await.map_err(|_| Halt::Gone)?;
        if job.source.input.has_login() {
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
            return self.verify_downloaded(plan, &job.content.checksums).await;
        }
        let remote = self.remote(job, source).await?;
        // Counted in the limiter's shares from here, so the jobs under its limit
        // make room for it before it probes.
        let paced = self.paced(remote.protocol.clone()).await?;
        let probe = self.probe(&remote).await?;
        let plan = {
            let _naming = self.shared.naming.lock().await;
            let plan = self.plan(job, previous, &probe).await?;
            self.record(&plan).await?;
            plan
        };
        let probed = self.store_probe(&probe, &plan).await?;
        let final_locator = probe.redirected_to.as_ref().unwrap_or(&job.source.input);
        let origin = origin_mark(job.placement.is_private_download, final_locator);
        let prepared = self.prepare(plan, origin).await?;
        let prefix = match self
            .start_hashing(&prepared.progress, &probed.content.checksums)
            .await
        {
            Ok(prefix) => prefix,
            Err(halt) => return Err(self.release(&prepared, halt).await),
        };
        if let Err(halt) = self.transfer(Arc::clone(&paced), remote, &prepared).await {
            prefix.abort();
            return Err(halt);
        }
        self.finish(&prepared, prefix).await
    }

    async fn paced(&self, protocol: Gateway) -> Result<Arc<Paced>, Halt> {
        let paced = self.shared.jobs.paced(self.id, protocol).await;
        Ok(Arc::new(paced.map_err(|_| Halt::Gone)?))
    }

    async fn prepare(&self, plan: Plan, origin: bw_core::ports::OriginMark) -> Result<Prepared, Halt> {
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
            origin,
        })
    }

    async fn transfer(&mut self, paced: Arc<Paced>, remote: Remote, prepared: &Prepared) -> Result<(), Halt> {
        let host = hosts::key(&remote.source.locator).filter(|_| prepared.can_split && !remote.is_private);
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

    async fn release(&self, prepared: &Prepared, halt: Halt) -> Halt {
        let progress = &prepared.progress;
        let (storage, checkpointer) = (&self.shared.storage, &self.shared.checkpointer);
        checkpointer.untrack(&self.shared.jobs, self.id).await;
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

/// The origin mark for a job: private jobs and non-URL inputs carry no
/// link. A URL's login is stripped before it is recorded.
pub(crate) fn origin_mark(
    is_private: bool,
    locator: &bw_core::locator::Locator,
) -> bw_core::ports::OriginMark {
    if is_private {
        return bw_core::ports::OriginMark::NoLink;
    }
    let bw_core::locator::Locator::Url(url) = locator else {
        return bw_core::ports::OriginMark::NoLink;
    };
    let text = url.as_str();
    let stripped = match (text.find("://"), text.find('@')) {
        (Some(scheme_end), Some(at)) if at > scheme_end + 3 => {
            let mut owned = String::with_capacity(text.len());
            owned.push_str(&text[..scheme_end + 3]);
            owned.push_str(&text[at + 1..]);
            owned
        }
        _ => text.to_owned(),
    };
    bw_core::ports::OriginMark::Url(stripped)
}

/// A dropped sender never stops the job.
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

#[cfg(test)]
mod tests {
    use super::origin_mark;
    use bw_core::locator::Locator;
    use bw_core::ports::OriginMark;

    #[test]
    fn origin_mark_strips_login_and_marks_private() {
        let url = Locator::parse("https://user:pass@files.example.com/a.iso").expect("url");
        assert_eq!(
            origin_mark(false, &url),
            OriginMark::Url("https://files.example.com/a.iso".to_owned())
        );
        assert_eq!(origin_mark(true, &url), OriginMark::NoLink);
    }
}
