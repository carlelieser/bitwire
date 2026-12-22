//! Several connections per job, each fetching its own range (ARCHITECTURE
//! §7.2). A connection that finishes takes half of the largest remaining
//! range; a slow one hands its range to a new connection; the count adapts
//! to the host; near the end the slowest range is raced. Each connection
//! first waits its turn under the per-host and global caps, and one that
//! fails while others run is retried on its own.

mod adapt;
mod content_check;
mod failed_bytes;
mod link;
mod measure;
mod open;
mod pending;
mod quiet;
mod range_checks;
mod received;
mod replace;
mod response;
mod retrying;
mod segment;

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bw_core::ids::JobId;
use bw_core::ports::{ClockPort, NetEnvPort, ProtocolPort, StoragePort, VerifyPort};
use bw_core::request::{RequestContext, RequestOptions, SourceRef};
use bw_core::validator::Validator;
use tokio::task::{Id, JoinSet};

use self::adapt::Adapt;
use self::link::Link;
use self::pending::Pending;
pub(crate) use self::quiet::Quiet;
pub(crate) use self::range_checks::{RangeChecks, with_pieces};
use self::replace::Handover;
use self::retrying::Retrying;
use crate::Tuning;
use crate::actor::Halt;
use crate::bandwidth::Pace;
use crate::caps::{Acquiring, HostCaps, Permit};
use crate::jobs::Jobs;
use crate::progress::Progress;
use crate::retry::Backoff;

/// What every connection of one job shares.
pub(crate) struct Fetch {
    pub protocol: Arc<dyn ProtocolPort>,
    pub storage: Arc<dyn StoragePort>,
    pub progress: Arc<Progress>,
    pub source: SourceRef,
    /// What every request of the attempt carries.
    pub context: RequestContext,
    pub validator: Option<Validator>,
    /// `None` when the size is unknown; a range may then end early.
    pub size: Option<u64>,
    /// How every request of the attempt is made.
    pub options: RequestOptions,
    /// Times each chunk as it arrives.
    pub clock: Arc<dyn ClockPort>,
    /// Hash each response that gives digests of its content.
    pub verifiers: Vec<Arc<dyn VerifyPort>>,
    /// Which content digests are checked, and what failing one does.
    pub range_checks: Arc<RangeChecks>,
    /// The source serves ranges of a known size, so a checked range can be
    /// asked for a piece at a time.
    pub can_split: bool,
    /// `Tuning::checked_piece`.
    pub piece: u64,
    /// Where connections keep, before bytes count, what those bytes rely on.
    pub jobs: Arc<Jobs>,
    pub job: JobId,
    /// Holds back every request of the job while it or its host is quiet.
    pub quiet: Quiet,
}

/// How many connections, how small a range may get, and how a failed
/// connection waits before it opens again.
pub(crate) struct Limits {
    pub start: usize,
    pub max: usize,
    pub min_segment: u64,
    pub tuning: Tuning,
    /// `connections.stall_after`: silence that shows a connection as stalled.
    pub stall_after: Duration,
    pub caps: HostCaps,
    pub backoff: Backoff,
    pub clock: Arc<dyn ClockPort>,
    pub net_env: Arc<dyn NetEnvPort>,
    /// How the limiter holds the job back.
    pub pace: Pace,
}

/// What the coordinator wakes for.
pub(crate) enum Turn {
    /// A connection ended.
    Ended(Id, Result<(), Halt>),
    /// A connection may open.
    Permitted(Permit),
    /// A failed connection's backoff is over.
    Due,
}

/// The running connections of one attempt.
pub(crate) struct Connections {
    fetch: Arc<Fetch>,
    min_segment: u64,
    tuning: Tuning,
    stall_after: Duration,
    adapt: Adapt,
    links: HashMap<Id, Link>,
    tasks: JoinSet<Result<(), Halt>>,
    /// Ranges no connection holds, opened as connections free up.
    unassigned: Vec<Pending>,
    /// Ranges of failed connections, waiting out their backoff.
    retrying: Vec<Retrying>,
    /// Ranges of retired connections, waiting for their last write.
    handovers: Vec<Handover>,
    backoff: Backoff,
    clock: Arc<dyn ClockPort>,
    net_env: Arc<dyn NetEnvPort>,
    sampled_at: Instant,
    caps: HostCaps,
    /// At most one wait at a time, so jobs take turns under a full cap.
    acquiring: Option<Acquiring>,
    pace: Pace,
    /// The limiter's waits for the job as of the last sample, and whether
    /// it waited in the sample before.
    waits: u64,
    is_paced: bool,
    /// The most connections the limit leaves room for, as of the last sample.
    paced_cap: Option<usize>,
}

impl Connections {
    pub fn new(fetch: Fetch, limits: &Limits, now: Instant) -> Self {
        Self {
            fetch: Arc::new(fetch),
            min_segment: limits.min_segment,
            tuning: limits.tuning,
            stall_after: limits.stall_after,
            adapt: Adapt::new(limits.start, limits.max, now),
            links: HashMap::new(),
            tasks: JoinSet::new(),
            unassigned: Vec::new(),
            retrying: Vec::new(),
            handovers: Vec::new(),
            backoff: limits.backoff,
            clock: Arc::clone(&limits.clock),
            net_env: Arc::clone(&limits.net_env),
            sampled_at: now,
            caps: limits.caps.clone(),
            acquiring: None,
            pace: limits.pace.clone(),
            waits: limits.pace.waits(),
            is_paced: false,
            paced_cap: limits.pace.most_connections(limits.stall_after / 2),
        }
    }

    /// Opens a connection per range, up to the connection count.
    pub fn start(&mut self, ranges: Vec<Range<u64>>, now: Instant) {
        self.unassigned = ranges.into_iter().rev().map(Pending::fresh).collect();
        self.fill(now);
    }

    /// Whether every range is fetched. Retired connections may still be
    /// waiting on a stalled stream; `close` cancels them.
    pub fn is_finished(&self) -> bool {
        let is_waiting = !self.retrying.is_empty() || !self.handovers.is_empty();
        self.running() == 0 && self.unassigned.is_empty() && !is_waiting
    }

    /// The connection count the job settled on.
    pub fn target(&self) -> usize {
        self.adapt.target
    }

    /// The connections it runs: its count, but no more than the limit
    /// leaves room for.
    pub fn allowed(&self) -> usize {
        self.paced_cap
            .map_or(self.adapt.target, |cap| cap.min(self.adapt.target))
    }

    /// The next connection to end, permit to arrive, or backoff or quiet
    /// period to end; `None` once no connection runs and none is waited for.
    pub async fn next(&mut self) -> Option<Turn> {
        let (has_tasks, is_acquiring) = (!self.tasks.is_empty(), self.acquiring.is_some());
        let due = self.next_due(self.clock.now());
        let backoff = due.map(|due| due.saturating_duration_since(self.clock.now()));
        let clock = Arc::clone(&self.clock);
        let acquiring = &mut self.acquiring;
        tokio::select! {
            () = clock.sleep(backoff.unwrap_or_default()), if due.is_some() => Some(Turn::Due),
            permit = async { acquiring.as_mut().expect("checked").await }, if is_acquiring => {
                Some(Turn::Permitted(permit))
            }
            Some(joined) = self.tasks.join_next_with_id(), if has_tasks => {
                // Tasks are only cancelled by `close`, so an error here is a panic; it propagates.
                let (id, outcome) = joined.unwrap_or_else(|error| std::panic::resume_unwind(error.into_panic()));
                Some(Turn::Ended(id, outcome))
            }
            else => None,
        }
    }

    pub fn on_turn(&mut self, turn: Turn, now: Instant) -> Result<(), Halt> {
        match turn {
            Turn::Ended(id, outcome) => self.on_ended(id, outcome, now),
            Turn::Permitted(permit) => {
                self.on_permitted(permit, now);
                Ok(())
            }
            Turn::Due => {
                self.on_due(now);
                Ok(())
            }
        }
    }

    /// Opens a connection with the permit waited for, unless the count
    /// has since dropped.
    fn on_permitted(&mut self, permit: Permit, now: Instant) {
        self.acquiring = None;
        let has_room = self.running() < self.allowed();
        if has_room && !self.is_quiet(now) && self.open_next(permit, now) {
            self.fill(now);
        }
        self.publish();
    }

    /// Hands the ended connection's slot on. A connection that failed
    /// while it still held a range is retried or fails the attempt, and the
    /// claims of a response it ended before checking are fetched again. Any
    /// `Retry-After` quiets the host for every job.
    fn on_ended(&mut self, id: Id, outcome: Result<(), Halt>, now: Instant) -> Result<(), Halt> {
        let link = self.links.remove(&id).expect("every task has a link");
        if let Err(Halt::Failure { failure, .. }) = &outcome {
            self.fetch.quiet.hold_back_host(failure, now);
        }
        match outcome {
            Err(halt) if link.read.rejected().is_some() => self.on_rejected(&link, halt)?,
            Err(halt) if !link.is_retired && !link.is_racer => self.on_failed(&link, halt, now)?,
            outcome => {
                self.requeue(&link);
                // The connection still writing the last claim ends on its
                // own; retiring it would let `close` cancel the write.
                if outcome.is_ok() && !link.segment.is_writing() {
                    self.retire_segment(&link.segment);
                }
            }
        }
        self.fill(now);
        self.publish();
        Ok(())
    }

    /// Stops every connection and waits until none can still write.
    pub async fn close(mut self) {
        self.fetch.progress.set_links(Vec::new());
        self.tasks.shutdown().await;
    }

    /// Starts a connection; it holds `permit` until it ends.
    fn open(&mut self, link: Link, permit: Permit) {
        let hold = link.segment.hold();
        if link.is_recheck {
            hold.keep(link.segment.remaining().end);
        }
        let task = link::run(Arc::clone(&self.fetch), hold, Arc::clone(&link.read));
        let id = self
            .tasks
            .spawn(async move {
                let _permit = permit;
                task.await
            })
            .id();
        self.links.insert(id, link);
    }

    /// Connections still fetching a range of their own.
    fn active(&self) -> impl Iterator<Item = (&Id, &Link)> {
        self.links.iter().filter(|(_, link)| !link.is_retired)
    }

    fn running(&self) -> usize {
        self.active().count()
    }
}
