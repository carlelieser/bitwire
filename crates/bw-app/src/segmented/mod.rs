//! Several connections per job, each fetching its own range (ARCHITECTURE
//! §7.2). A connection that finishes takes half of the largest remaining
//! range; a slow one hands its range to a new connection; the count adapts
//! to the host; near the end the slowest range is raced.

mod adapt;
mod link;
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

use self::adapt::{Adapt, Change, is_slow, median};
use self::link::Link;
use self::segment::Segment;
use crate::Tuning;
use crate::actor::Halt;
use crate::live::ConnectionInfo;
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

    /// The next connection to end; `None` once all have.
    pub async fn next(&mut self) -> Option<(Id, Result<(), Halt>)> {
        let joined = self.tasks.join_next_with_id().await?;
        // Tasks are only cancelled by `close`, so an error here is a panic; it propagates.
        Some(joined.unwrap_or_else(|error| std::panic::resume_unwind(error.into_panic())))
    }

    /// Hands the ended connection's slot on. Fails the attempt when a
    /// connection that still held a range failed, unless the server only
    /// pushed back while others still run.
    pub fn on_ended(&mut self, (id, outcome): (Id, Result<(), Halt>), now: Instant) -> Result<(), Halt> {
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

    /// Measures every connection, replaces slow ones, and adapts the count.
    pub fn sample(&mut self, now: Instant) {
        let elapsed = now.saturating_duration_since(self.sampled_at).as_millis().max(1);
        self.sampled_at = now;
        for link in self.links.values_mut() {
            let read = link.read.load(std::sync::atomic::Ordering::Relaxed);
            let gained = u128::from(read - link.sampled);
            link.bytes_per_second = u64::try_from(gained * 1_000 / elapsed).unwrap_or(u64::MAX);
            link.sampled = read;
        }
        self.replace_slow(now);
        let total = self.active().map(|(_, link)| link.bytes_per_second).sum();
        if self.adapt.observe(total, now, &self.tuning) == Change::Drop
            && let Some(id) = self.slowest()
        {
            self.retire(id);
        }
        self.fill(now);
        self.publish();
    }

    /// Shows the running connections in the job's progress.
    fn publish(&self) {
        let links = self
            .active()
            .map(|(_, link)| ConnectionInfo {
                remaining: link.segment.remaining(),
                bytes_per_second: link.bytes_per_second,
                is_racer: link.is_racer,
            })
            .collect();
        self.fetch.progress.set_links(links);
    }

    /// Stops every connection and waits until none can still write.
    pub async fn close(mut self) {
        self.fetch.progress.set_links(Vec::new());
        self.tasks.shutdown().await;
    }

    fn open(&mut self, segment: Arc<Segment>, now: Instant, is_racer: bool) {
        let link = Link::new(Arc::clone(&segment), now, is_racer);
        let task = link::run(Arc::clone(&self.fetch), segment, Arc::clone(&link.read));
        let id = self.tasks.spawn(task).id();
        self.links.insert(id, link);
    }

    /// Connections still fetching a range of their own.
    fn active(&self) -> impl Iterator<Item = (&Id, &Link)> {
        self.links.iter().filter(|(_, link)| !link.is_retired)
    }

    fn running(&self) -> usize {
        self.active().count()
    }

    /// Opens connections up to the count: unassigned ranges first, then
    /// halves of the largest, then in the endgame a race.
    fn fill(&mut self, now: Instant) {
        while self.running() < self.adapt.target {
            let Some(range) = self.unassigned.pop().or_else(|| self.steal()) else {
                self.race(now);
                return;
            };
            self.open(Arc::new(Segment::new(range)), now, false);
        }
    }

    fn steal(&self) -> Option<Range<u64>> {
        let (_, largest) = self.active().max_by_key(|(_, link)| {
            let rest = link.segment.remaining();
            rest.end - rest.start
        })?;
        largest.segment.give_away(self.min_segment)
    }
}

impl Connections {
    /// Races the slowest range when little is left, so one stalled
    /// connection cannot hold up the whole job. A connection is raced only
    /// once it has run for a sample.
    fn race(&mut self, now: Instant) {
        if !self.is_endgame() {
            return;
        }
        let Some(id) = self.slowest() else {
            return;
        };
        let link = &self.links[&id];
        if now.saturating_duration_since(link.opened_at) < self.tuning.sample_every {
            return;
        }
        let segment = Arc::clone(&link.segment);
        if !segment.is_done() && segment.start_race() {
            self.open(segment, now, true);
        }
    }

    fn is_endgame(&self) -> bool {
        let Some(size) = self.fetch.size else {
            return false;
        };
        let held = self.active().filter(|(_, link)| !link.is_racer);
        let left: u64 = held
            .map(|(_, link)| link.segment.remaining())
            .chain(self.unassigned.iter().cloned())
            .map(|range| range.end - range.start)
            .sum();
        u128::from(left) * 1_000 <= u128::from(size) * u128::from(self.tuning.endgame_permille)
    }

    fn slowest(&self) -> Option<Id> {
        let held = self.active().filter(|(_, link)| !link.is_racer);
        held.min_by_key(|(_, link)| link.bytes_per_second)
            .map(|(id, _)| *id)
    }

    /// Retires connections under `slow_percent` of the median speed for
    /// `slow_for`; their ranges go to new connections.
    fn replace_slow(&mut self, now: Instant) {
        let tuning = self.tuning;
        let is_measured = |link: &Link| {
            !link.is_retired
                && !link.is_racer
                && now.saturating_duration_since(link.opened_at) >= tuning.sample_every
        };
        let mut speeds: Vec<u64> = self
            .links
            .values()
            .filter(|link| is_measured(link))
            .map(|link| link.bytes_per_second)
            .collect();
        let Some(median) = median(&mut speeds).filter(|_| speeds.len() >= 2) else {
            return;
        };
        let mut slow = Vec::new();
        for (id, link) in self.links.iter_mut().filter(|(_, link)| is_measured(link)) {
            if !is_slow(link.bytes_per_second, median, &tuning) {
                link.slow_since = None;
                continue;
            }
            let since = *link.slow_since.get_or_insert(now);
            if now.saturating_duration_since(since) >= tuning.slow_for {
                slow.push(*id);
            }
        }
        for id in slow {
            self.retire(id);
        }
    }

    /// Takes the connection's range away; it goes to the next one to open.
    fn retire(&mut self, id: Id) {
        let segment = Arc::clone(&self.links[&id].segment);
        let rest = segment.take_rest();
        if !rest.is_empty() {
            self.unassigned.push(rest);
        }
        self.retire_segment(&segment);
    }

    /// Every other connection on a finished or retired segment ends soon.
    fn retire_segment(&mut self, segment: &Arc<Segment>) {
        let sharing = self
            .links
            .values_mut()
            .filter(|link| Arc::ptr_eq(&link.segment, segment));
        for link in sharing {
            link.is_retired = true;
        }
    }
}

/// The server asked for fewer requests (429, 503, other 5xx).
fn is_push_back(halt: &Halt) -> bool {
    matches!(halt, Halt::Failure { failure, .. } if failure.kind == JobErrorKind::HttpStatus && failure.retry != Retry::Fatal)
}
