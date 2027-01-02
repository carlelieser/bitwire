//! Several connections per job, each fetching its own range. A connection
//! that finishes takes half of the largest remaining range; a slow one
//! hands its range to a new connection; near the end the slowest range is
//! raced.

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
mod turns;

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bw_core::ids::JobId;
use bw_core::ports::{ClockPort, NetEnvPort, RandomPort, StoragePort, VerifyPort};
use bw_core::request::{RequestContext, RequestOptions, SourceRef};
use bw_core::validator::Validator;
use tokio::task::{Id, JoinSet};

use self::adapt::Adapt;
use self::link::{Lane, Link};
use self::pending::Pending;
pub(crate) use self::quiet::Quiet;
pub(crate) use self::range_checks::RangeChecks;
use self::replace::Handover;
use self::retrying::Retrying;
use crate::Tuning;
use crate::actor::Halt;
use crate::bandwidth::{Pace, Paced};
use crate::caps::{Acquiring, HostCaps, Permit, Pressure};
use crate::jobs::Jobs;
use crate::progress::Progress;
use crate::retry::Backoff;
use crate::settings::SettingsReader;

pub(crate) struct Fetch {
    pub protocol: Arc<Paced>,
    pub storage: Arc<dyn StoragePort>,
    pub progress: Arc<Progress>,
    pub source: SourceRef,
    pub context: RequestContext,
    pub validator: Option<Validator>,
    /// `None` when the size is unknown; a range may then end early.
    pub size: Option<u64>,
    /// How every request of the attempt is made, but for its proxy.
    pub options: RequestOptions,
    /// The settings in effect, whose proxy each new request takes.
    pub settings: SettingsReader,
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
    pub random: Arc<dyn RandomPort>,
    pub pace: Pace,
}

pub(crate) enum Turn {
    /// A connection ended.
    Ended(Id, Result<(), Halt>),
    /// A connection may open.
    Permitted(Permit),
    /// A failed connection's backoff is over.
    Due,
    /// Who holds or wants the caps' places changed.
    Pressed,
}

pub(crate) struct Connections {
    fetch: Arc<Fetch>,
    min_segment: u64,
    tuning: Tuning,
    stall_after: Duration,
    adapt: Adapt,
    links: BTreeMap<Id, Link>,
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
    random: Arc<dyn RandomPort>,
    sampled_at: Instant,
    caps: HostCaps,
    /// At most one wait at a time, so jobs take turns under a full cap.
    acquiring: Option<Acquiring>,
    pressure: Pressure,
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
            links: BTreeMap::new(),
            tasks: JoinSet::new(),
            unassigned: Vec::new(),
            retrying: Vec::new(),
            handovers: Vec::new(),
            backoff: limits.backoff,
            clock: Arc::clone(&limits.clock),
            net_env: Arc::clone(&limits.net_env),
            random: Arc::clone(&limits.random),
            sampled_at: now,
            caps: limits.caps.clone(),
            acquiring: None,
            pressure: limits.caps.pressure(),
            pace: limits.pace.clone(),
            waits: limits.pace.waits(),
            is_paced: false,
            paced_cap: limits.pace.most_connections(limits.stall_after / 2),
        }
    }

    pub fn start(&mut self, ranges: Vec<Range<u64>>, now: Instant) {
        self.unassigned = ranges.into_iter().rev().map(Pending::fresh).collect();
        self.fill(now);
    }

    /// Retired connections may still be waiting on a stalled stream; `close`
    /// cancels them.
    pub fn is_finished(&self) -> bool {
        let is_waiting = !self.retrying.is_empty() || !self.handovers.is_empty();
        self.running() == 0 && self.unassigned.is_empty() && !is_waiting
    }

    pub fn target(&self) -> usize {
        self.adapt.target
    }

    /// The connections it runs: its count, but no more than the limit
    /// leaves room for.
    pub fn allowed(&self) -> usize {
        self.paced_cap
            .map_or(self.adapt.target, |cap| cap.min(self.adapt.target))
    }

    /// The next connection to end, permit to arrive, backoff or quiet
    /// period to end, or change in who holds the caps' places while that
    /// matters; `None` once no connection runs and none is waited for.
    pub async fn next(&mut self) -> Option<Turn> {
        let (has_tasks, is_acquiring) = (!self.tasks.is_empty(), self.acquiring.is_some());
        let is_pressed = self.is_pressed();
        let due = self.next_due(self.clock.now());
        let backoff = due.map(|due| due.saturating_duration_since(self.clock.now()));
        let clock = Arc::clone(&self.clock);
        let (tasks, acquiring, pressure) = (&mut self.tasks, &mut self.acquiring, &mut self.pressure);
        select_turn(Wait {
            tasks,
            acquiring,
            pressure,
            clock,
            backoff,
            due,
            has_tasks,
            is_acquiring,
            is_pressed,
        })
        .await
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
        let lane = Lane {
            hold,
            read: Arc::clone(&link.read),
            permit,
        };
        let id = self.tasks.spawn(link::run(Arc::clone(&self.fetch), lane)).id();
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

struct Wait<'a> {
    tasks: &'a mut JoinSet<Result<(), Halt>>,
    acquiring: &'a mut Option<Acquiring>,
    pressure: &'a mut Pressure,
    clock: Arc<dyn ClockPort>,
    backoff: Option<Duration>,
    due: Option<Instant>,
    has_tasks: bool,
    is_acquiring: bool,
    is_pressed: bool,
}

async fn select_turn(wait: Wait<'_>) -> Option<Turn> {
    let Wait {
        tasks,
        acquiring,
        pressure,
        clock,
        backoff,
        due,
        has_tasks,
        is_acquiring,
        is_pressed,
    } = wait;
    // Biased, and pressure last: it is fed from outside, so a steady
    // stream of changes could otherwise starve the other branches.
    tokio::select! {
        biased;
        Some(joined) = tasks.join_next_with_id(), if has_tasks => {
            // Tasks are only cancelled by `close`, so an error here is a panic; it propagates.
            let (id, outcome) = joined.unwrap_or_else(|error| std::panic::resume_unwind(error.into_panic()));
            Some(Turn::Ended(id, outcome))
        }
        permit = async { acquiring.as_mut().expect("checked").await }, if is_acquiring => {
            Some(Turn::Permitted(permit))
        }
        () = clock.sleep(backoff.unwrap_or_default()), if due.is_some() => Some(Turn::Due),
        () = pressure.changed(), if is_pressed => Some(Turn::Pressed),
        else => None,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use bw_core::ids::{JobId, ResourceId, SourceId};
    use bw_core::locator::Locator;
    use bw_core::request::SourceRef;
    use bw_testkit::fakes::PausedClock;
    use tokio::task::JoinSet;

    use super::{Wait, select_turn};
    use crate::Settings;
    use crate::caps::ConnectionCaps;

    #[tokio::test(start_paused = true)]
    async fn an_ended_connection_wins_over_ready_pressure() {
        let clock: Arc<dyn bw_core::ports::ClockPort> = Arc::new(PausedClock::default());
        let settings = Settings::new(std::path::PathBuf::from("/tmp"));
        let caps = ConnectionCaps::new(&settings, Arc::clone(&clock));
        let locator = Locator::parse("https://example.com/file.bin").expect("fixture URL");
        let source = SourceRef {
            id: SourceId::from_parts(0, 0),
            resource: ResourceId::from_parts(0, 0),
            locator,
            state: None,
        };
        let job = JobId::from_parts(0, 0);
        let host_caps = caps.for_job(&source, job);
        let mut pressure = host_caps.pressure();
        let mut tasks: JoinSet<Result<(), crate::actor::Halt>> = JoinSet::new();
        tasks.spawn(async { Ok(()) });
        // Let the task finish, but not join it: the join is what the
        // select polls. Then bump pressure, so both branches are
        // ready when the select runs.
        tokio::task::yield_now().await;
        let claim = host_caps.claim().expect("job owns the caps");
        let mut acquiring: Option<crate::caps::Acquiring> = None;
        let result = select_turn(Wait {
            tasks: &mut tasks,
            acquiring: &mut acquiring,
            pressure: &mut pressure,
            clock: Arc::clone(&clock),
            backoff: None,
            due: None,
            has_tasks: true,
            is_acquiring: false,
            is_pressed: true,
        })
        .await;
        drop(claim);
        assert!(matches!(result, Some(super::Turn::Ended(_, Ok(())))));
    }
}
