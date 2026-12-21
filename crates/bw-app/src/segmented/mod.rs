//! Several connections per job, each fetching its own range (ARCHITECTURE
//! §7.2). A connection that finishes takes half of the largest remaining
//! range; a slow one hands its range to a new connection; the count adapts
//! to the host; near the end the slowest range is raced. Each connection
//! first waits its turn under the per-host and global caps.

mod adapt;
mod link;
mod measure;
mod open;
mod replace;
mod segment;

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;
use std::time::Instant;

use bw_core::job::JobErrorKind;
use bw_core::ports::{ProtocolPort, Retry, StoragePort};
use bw_core::request::SourceRef;
use bw_core::validator::Validator;
use tokio::task::{Id, JoinSet};

use self::adapt::Adapt;
use self::link::Link;
use crate::Tuning;
use crate::actor::Halt;
use crate::caps::{Acquiring, HostCaps, Permit};
use crate::progress::Progress;

/// What every connection of one job shares.
pub(crate) struct Fetch {
    pub protocol: Arc<dyn ProtocolPort>,
    pub storage: Arc<dyn StoragePort>,
    pub progress: Arc<Progress>,
    pub source: SourceRef,
    pub validator: Option<Validator>,
    /// `None` when the size is unknown; a range may then end early.
    pub size: Option<u64>,
}

/// How many connections, and how small a range may get.
pub(crate) struct Limits {
    pub start: usize,
    pub max: usize,
    pub min_segment: u64,
    pub tuning: Tuning,
    pub caps: HostCaps,
}

/// What the coordinator wakes for.
pub(crate) enum Turn {
    /// A connection ended.
    Ended(Id, Result<(), Halt>),
    /// A connection may open.
    Permitted(Permit),
}

/// The running connections of one attempt.
pub(crate) struct Connections {
    fetch: Arc<Fetch>,
    min_segment: u64,
    tuning: Tuning,
    adapt: Adapt,
    links: HashMap<Id, Link>,
    tasks: JoinSet<Result<(), Halt>>,
    /// Ranges no connection holds, opened as connections free up.
    unassigned: Vec<Range<u64>>,
    sampled_at: Instant,
    caps: HostCaps,
    /// At most one wait at a time, so jobs take turns under a full cap.
    acquiring: Option<Acquiring>,
}

impl Connections {
    pub fn new(fetch: Fetch, limits: &Limits, now: Instant) -> Self {
        Self {
            fetch: Arc::new(fetch),
            min_segment: limits.min_segment,
            tuning: limits.tuning,
            adapt: Adapt::new(limits.start, limits.max, now),
            links: HashMap::new(),
            tasks: JoinSet::new(),
            unassigned: Vec::new(),
            sampled_at: now,
            caps: limits.caps.clone(),
            acquiring: None,
        }
    }

    /// Opens a connection per range, up to the connection count.
    pub fn start(&mut self, mut ranges: Vec<Range<u64>>, now: Instant) {
        ranges.reverse();
        self.unassigned = ranges;
        self.fill(now);
    }

    /// Whether every range is fetched. Retired connections may still be
    /// waiting on a stalled stream; `close` cancels them.
    pub fn is_finished(&self) -> bool {
        self.running() == 0 && self.unassigned.is_empty()
    }

    /// The connection count the job settled on.
    pub fn target(&self) -> usize {
        self.adapt.target
    }

    /// The next connection to end or permit to arrive; `None` once no
    /// connection runs and none is waited for.
    pub async fn next(&mut self) -> Option<Turn> {
        let (has_tasks, is_acquiring) = (!self.tasks.is_empty(), self.acquiring.is_some());
        let acquiring = &mut self.acquiring;
        tokio::select! {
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
        }
    }

    /// Opens a connection with the permit waited for, unless the count
    /// has since dropped.
    fn on_permitted(&mut self, permit: Permit, now: Instant) {
        self.acquiring = None;
        if self.running() < self.adapt.target && self.open_next(permit, now) {
            self.fill(now);
        }
        self.publish();
    }

    /// Hands the ended connection's slot on. Fails the attempt when a
    /// connection that still held a range failed, unless the server only
    /// pushed back while others still run.
    fn on_ended(&mut self, id: Id, outcome: Result<(), Halt>, now: Instant) -> Result<(), Halt> {
        let link = self.links.remove(&id).expect("every task has a link");
        match outcome {
            Ok(()) => self.retire_segment(&link.segment),
            Err(_) if link.is_retired || link.is_racer => {}
            Err(halt) if is_push_back(&halt) && self.running() > 0 => {
                let rest = link.segment.take_rest();
                self.unassigned.extend(Some(rest).filter(|rest| !rest.is_empty()));
                self.adapt.push_back(self.running());
            }
            Err(halt) => return Err(halt),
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
        let (segment, read) = (Arc::clone(&link.segment), Arc::clone(&link.read));
        let task = link::run(Arc::clone(&self.fetch), segment, read);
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

/// The server asked for fewer requests (429, 503, other 5xx).
fn is_push_back(halt: &Halt) -> bool {
    matches!(halt, Halt::Failure { failure, .. } if failure.kind == JobErrorKind::HttpStatus && failure.retry != Retry::Fatal)
}
