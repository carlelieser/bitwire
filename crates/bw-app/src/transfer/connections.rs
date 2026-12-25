//! How an attempt's connections are limited and run (ARCHITECTURE §7.2).

use std::sync::Arc;

use bw_core::path::{ConflictPolicy, TargetPath};

use super::remote::Remote;
use super::{Attempt, Prepared, stopped};
use crate::actor::Halt;
use crate::bandwidth::{Pace, Paced};
use crate::halt::{file_exists, storage_halt};
use crate::hosts;
use crate::retry::Backoff;
use crate::segmented::{Connections, Fetch, Limits, Quiet};

impl Attempt<'_> {
    /// What fetches the job's ranges, and the limits it runs under.
    pub(super) async fn fetching(
        &self,
        paced: Arc<Paced>,
        remote: Remote,
        prepared: &Prepared,
    ) -> Result<(Fetch, Limits), Halt> {
        let range_checks = self.range_checks(prepared).await?;
        let limits = self.limits(prepared, &remote, paced.pace()).await;
        let fetch = Fetch {
            protocol: paced,
            storage: Arc::clone(&self.shared.storage),
            progress: Arc::clone(&prepared.progress),
            source: remote.source,
            context: remote.context,
            validator: prepared.resource.validator.clone(),
            size: prepared.resource.size,
            options: self.shared.settings.get().request_options(),
            settings: self.shared.settings.reader(),
            clock: Arc::clone(&self.shared.jobs.clock),
            verifiers: self.shared.verifiers.clone(),
            range_checks,
            can_split: prepared.can_split,
            piece: limits.tuning.checked_piece,
            jobs: Arc::clone(&self.shared.jobs),
            job: self.id,
            quiet: Quiet::new(limits.caps.clone(), limits.backoff),
        };
        Ok((fetch, limits))
    }

    /// One connection unless the source serves ranges of a known size;
    /// otherwise start from what was learned about the host, up to the
    /// job's own limit or `connections.per_job`. Either way the connections
    /// count against the host's caps, and under a limit `pace` caps them.
    pub(super) async fn limits(&self, prepared: &Prepared, remote: &Remote, pace: Pace) -> Limits {
        let server = hosts::key(&remote.source.locator);
        let host = server.as_deref().filter(|_| prepared.can_split);
        let settings = self.shared.settings.get();
        let max = if prepared.can_split {
            remote.max_connections.unwrap_or(settings.connections_per_job)
        } else {
            1
        };
        let learned = match host {
            Some(host) => hosts::learned_connections(self.shared, host).await,
            None => None,
        };
        let caps = self.shared.caps.for_job(&remote.source, self.id);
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
            random: Arc::clone(&self.shared.random),
            pace,
        }
    }

    /// Runs the connections until all are done, one fails, or a stop comes,
    /// sampling their speeds as it goes. Returns the count they settled on.
    pub(super) async fn run_connections(
        &mut self,
        mut connections: Connections,
        watched: Option<&TargetPath>,
    ) -> (Result<(), Halt>, usize) {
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
                    if let Err(halt) = self.refuse_taken(watched).await {
                        break Err(halt);
                    }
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

    /// Stops a job under `Skip` once a file takes its name, so it fetches
    /// no more.
    async fn refuse_taken(&self, watched: Option<&TargetPath>) -> Result<(), Halt> {
        let Some(target) = watched else {
            return Ok(());
        };
        let is_taken = self.shared.storage.exists(target).await.map_err(storage_halt)?;
        if is_taken {
            return Err(file_exists(ConflictPolicy::Skip));
        }
        Ok(())
    }
}
