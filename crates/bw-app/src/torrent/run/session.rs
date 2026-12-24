//! A torrent attempt's time in its swarm: join, follow the session's
//! events, and checkpoint what verified, until every selected piece is
//! on disk or the attempt halts.

use std::time::{Duration, Instant};

use bw_core::ids::JobId;
use bw_core::job::Event;
use bw_core::ports::{DomainEvent, StateWrite, SwarmEvent, SwarmJob, SwarmPort, SwarmSession};

use super::tally::Tally;
use super::{Parts, unfinished};
use crate::actor::Halt;
use crate::halt::{app_failure, protocol_failure, storage_halt};
use crate::transfer::{Attempt, stopped};

/// What one event leaves the attempt to do.
enum Next {
    Go,
    Done,
    Halt(Halt),
}

impl Attempt<'_> {
    /// Joins the swarm and follows it until every selected piece is
    /// verified; the session has left by the time this returns.
    pub(super) async fn swarm_run(
        &mut self,
        swarm: &dyn SwarmPort,
        tally: &mut Tally,
        parts: &Parts,
    ) -> Result<(), Halt> {
        let jobs = &self.shared.jobs;
        jobs.apply(self.id, Event::ProbeSucceeded, "swarm")
            .await
            .map_err(|_| Halt::Gone)?;
        if tally.is_done() {
            return Ok(());
        }
        let joining = swarm_job(self.id, tally, parts);
        // The record and the store were checked before the parts opened,
        // so a job that does not fit can only be a bug (A-89).
        debug_assert!(joining.check().is_ok(), "{joining:?} does not fit its torrent");
        let storage = std::sync::Arc::clone(&self.shared.storage);
        let mut session = swarm.join(joining, storage).await.map_err(protocol_failure)?;
        tally.rejoined();
        let outcome = self.follow(&mut *session, tally, parts).await;
        // A flush that failed as the session left fails the job (§6.3).
        let left = session.leave().await.map_err(storage_halt);
        left.and(outcome)
    }

    async fn follow(
        &mut self,
        session: &mut dyn SwarmSession,
        tally: &mut Tally,
        parts: &Parts,
    ) -> Result<(), Halt> {
        let clock = std::sync::Arc::clone(&self.shared.jobs.clock);
        let mut due = Due {
            last: clock.now(),
            interval: self.shared.settings.get().checkpoint_interval,
        };
        loop {
            let wait = due.wait(tally, clock.now());
            let event = tokio::select! {
                biased;
                stop = stopped(self.stop) => return Err(Halt::Stopped(stop)),
                () = sleep_or_never(&*clock, wait) => None,
                event = session.next_event() => Some(event),
            };
            let next = event.map_or(Next::Go, |event| handle(tally, event));
            if due.wait(tally, clock.now()) == Some(Duration::ZERO) {
                self.checkpoint_torrent(tally, parts).await?;
                due.last = clock.now();
            }
            match next {
                Next::Go => {}
                Next::Done => return Ok(()),
                Next::Halt(halt) => return Err(halt),
            }
        }
    }

    /// Flushes the parts, then records the pieces verified since, with the
    /// job's completed bytes, and tells clients.
    pub(super) async fn checkpoint_torrent(&self, tally: &mut Tally, parts: &Parts) -> Result<(), Halt> {
        let storage = self.shared.storage.as_ref();
        parts.flush(storage).await.map_err(storage_halt)?;
        tally.record_flushed();
        let completed = tally.completed_bytes();
        let total = tally.selected_bytes();
        let write = StateWrite::PutTorrentProgress {
            job: self.id,
            progress: Box::new(tally.progress.clone()),
        };
        let record = |job: &mut bw_core::ports::JobRecord| {
            job.completed_bytes = completed;
            job.total_bytes = Some(total);
        };
        let jobs = &self.shared.jobs;
        jobs.update(self.id, record, vec![write])
            .await
            .map_err(app_failure)?;
        jobs.events.publish(DomainEvent::JobProgress {
            job: self.id,
            completed_bytes: completed,
            total_bytes: Some(total),
            bytes_per_second: tally.stats.download_rate,
            connections: tally.stats.peers,
            verified_bytes: None,
        });
        Ok(())
    }
}

/// The swarm job of the attempt at `job`, from what its tally and parts
/// hold.
pub(super) fn swarm_job(job: JobId, tally: &Tally, parts: &Parts) -> SwarmJob {
    SwarmJob {
        job,
        info_hashes: tally.torrent.info_hashes(),
        torrent: Some(std::sync::Arc::clone(&tally.torrent)),
        parts: parts.files.clone(),
        part_store: parts.store,
        priorities: tally.priorities.clone(),
        have: tally.progress.have.clone(),
        down: None,
        up: None,
        // The torrent is known, so a public one may use them at once and a
        // private one never does (§6.3, "Before metadata").
        is_discovery_allowed: true,
    }
}

fn handle(tally: &mut Tally, event: SwarmEvent) -> Next {
    match event {
        // A piece counts once its bytes are durable, never on its hash
        // alone (§6.3, "Durable").
        SwarmEvent::Durable { pieces } => {
            for piece in pieces {
                tally.verified(piece);
            }
            if tally.is_done() { Next::Done } else { Next::Go }
        }
        SwarmEvent::Stats(stats) => {
            tally.counted(stats);
            Next::Go
        }
        SwarmEvent::Finished if tally.is_done() => Next::Done,
        SwarmEvent::Finished => Next::Halt(unfinished(tally)),
        SwarmEvent::Failed(error) => Next::Halt(protocol_failure(error)),
        SwarmEvent::StorageFailed(error) => Next::Halt(storage_halt(error)),
        // A piece that hashed right waits for its `Durable`; one that
        // hashed wrong is fetched again; metadata is only asked for by a
        // job without it.
        SwarmEvent::PieceVerified(_) | SwarmEvent::PieceFailed(_) | SwarmEvent::Metadata(_) => Next::Go,
    }
}

/// When the pieces verified since the last checkpoint are due to be
/// recorded: an interval after it.
struct Due {
    last: Instant,
    interval: Duration,
}

impl Due {
    /// How long until the pending pieces are due, zero once they are;
    /// `None` with none pending.
    fn wait(&self, tally: &Tally, now: Instant) -> Option<Duration> {
        if !tally.has_pending() {
            return None;
        }
        Some(self.interval.saturating_sub(now.duration_since(self.last)))
    }
}

async fn sleep_or_never(clock: &dyn bw_core::ports::ClockPort, wait: Option<Duration>) {
    match wait {
        Some(wait) => clock.sleep(wait).await,
        None => std::future::pending().await,
    }
}
