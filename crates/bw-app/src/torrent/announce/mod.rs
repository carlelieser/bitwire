//! A tracker's failure never fails the job: the tracker waits out its
//! backoff and the next one is asked.

mod engine_wide;
mod flight;
mod leave;
mod read;
mod sources;
mod tiers;
mod view;

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bw_core::ids::JobId;
use bw_core::ports::ClockPort;
use bw_core::torrent::announce::{
    Announce, AnnounceEvent, AnnounceReply, MAX_INTERVAL, MIN_INTERVAL, TrackerError,
};
use url::Url;

pub(crate) use engine_wide::Announcing;
use flight::{Flight, Target};
pub(crate) use sources::{AnnounceSources, parse_stored};
use tiers::{FIRST_BACKOFF, Seat, Tiers};
pub use view::{TrackerOutcome, TrackerView};

pub(crate) const NO_LISTENER_RECHECK: Duration = Duration::from_secs(60);
/// BEP 3's default.
const WANTED_PEERS: u32 = 50;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Figures {
    pub port: Option<u16>,
    pub uploaded: u64,
    pub downloaded: u64,
    pub left: u64,
}

pub(crate) enum Step {
    Due,
    Settled(Vec<SocketAddr>),
}

struct Round {
    event: AnnounceEvent,
    hash: usize,
    from: Seat,
    interval: Option<Duration>,
}

pub(crate) struct Announcer {
    job: JobId,
    tiers: Tiers,
    hashes: Vec<[u8; 20]>,
    key: u32,
    announcing: Arc<Announcing>,
    clock: Arc<dyn ClockPort>,
    due: Instant,
    event: AnnounceEvent,
    round: Option<Round>,
    flight: Option<Flight>,
    tracker_ids: HashMap<(usize, Url), String>,
    started: Vec<(usize, Url)>,
    outcomes: HashMap<Url, TrackerOutcome>,
}

impl Announcer {
    pub fn new(job: JobId, sources: &AnnounceSources, shared: &crate::engine::Shared) -> Self {
        let clock = Arc::clone(&shared.jobs.clock);
        let announcing = Arc::clone(&shared.announcing);
        let announcer = Self {
            job,
            tiers: Tiers::new(sources.tiers.clone()),
            hashes: sources.hashes.clone(),
            key: announcing.key(job),
            announcing,
            due: clock.now(),
            clock,
            event: AnnounceEvent::Started,
            round: None,
            flight: None,
            tracker_ids: HashMap::new(),
            started: Vec::new(),
            outcomes: HashMap::new(),
        };
        announcer.show();
        announcer
    }

    /// Cancel-safe: an announce in flight stays in flight.
    pub async fn next(&mut self) -> Step {
        if let Some(flight) = &mut self.flight {
            let result = flight.reply().await;
            let flight = self.flight.take().expect("an announce in flight");
            return Step::Settled(self.settle(&flight, result));
        }
        if self.tiers.is_empty() {
            return std::future::pending().await;
        }
        let wait = self.due.saturating_duration_since(self.clock.now());
        if !wait.is_zero() {
            self.clock.sleep(wait).await;
        }
        Step::Due
    }

    pub fn completed(&mut self) {
        if self.started.is_empty() || self.event == AnnounceEvent::Completed {
            return;
        }
        self.event = AnnounceEvent::Completed;
        self.due = self.clock.now();
    }

    pub fn launch(&mut self, figures: &Figures) {
        let now = self.clock.now();
        if now < self.due || self.flight.is_some() {
            return;
        }
        let Some(port) = figures.port.filter(|port| *port != 0) else {
            self.due = now + NO_LISTENER_RECHECK;
            return;
        };
        let event = self.event;
        let round = self.round.get_or_insert(Round {
            event,
            hash: 0,
            from: Seat { tier: 0, index: 0 },
            interval: None,
        });
        let (hash, from, event) = (round.hash, round.from, round.event);
        let Some(seat) = self.tiers.next_ready(from, now) else {
            return self.next_hash();
        };
        let url = self.tiers.get(seat).expect("a ready seat").url.clone();
        let target = Target { seat, hash, url };
        let announce = self.announce(
            &target,
            event,
            Figures {
                port: Some(port),
                ..*figures
            },
        );
        self.flight = Some(self.send(target, announce));
    }

    fn announce(&self, target: &Target, event: AnnounceEvent, figures: Figures) -> Announce {
        let wanted = if event == AnnounceEvent::Stopped {
            0
        } else {
            WANTED_PEERS
        };
        let hash = target.hash;
        Announce {
            info_hash: self.hashes[hash],
            peer_id: self.announcing.peer_id,
            port: figures.port.unwrap_or_default(),
            uploaded: figures.uploaded,
            downloaded: figures.downloaded,
            left: figures.left,
            event,
            wanted,
            key: self.key,
            tracker_id: self.tracker_ids.get(&(hash, target.url.clone())).cloned(),
        }
    }

    fn settle(&mut self, flight: &Flight, result: Result<AnnounceReply, TrackerError>) -> Vec<SocketAddr> {
        let now = self.clock.now();
        self.outcomes
            .insert(flight.target.url.clone(), TrackerOutcome::of(&result));
        self.show();
        let Some(round) = self.round.as_mut() else {
            return Vec::new();
        };
        let seat = flight.target.seat;
        let reply = match result {
            Ok(reply) => reply,
            Err(_) => {
                self.tiers.failed(seat, now);
                round.from = Seat {
                    index: seat.index + 1,
                    ..seat
                };
                return Vec::new();
            }
        };
        self.tiers.answered(seat);
        let interval = clamped(&reply);
        round.interval = Some(round.interval.map_or(interval, |known| known.min(interval)));
        let answered = (flight.target.hash, flight.target.url.clone());
        if let Some(id) = reply.tracker_id {
            self.tracker_ids.insert(answered.clone(), id);
        }
        if !self.started.contains(&answered) {
            self.started.push(answered);
        }
        self.next_hash();
        reply.peers
    }

    fn next_hash(&mut self) {
        let Some(round) = self.round.as_mut() else { return };
        round.hash += 1;
        round.from = Seat { tier: 0, index: 0 };
        if round.hash < self.hashes.len() {
            return;
        }
        let round = self.round.take().expect("a round");
        let now = self.clock.now();
        match round.interval {
            Some(interval) => {
                if self.event == round.event {
                    self.event = AnnounceEvent::Regular;
                }
                self.due = now + interval;
            }
            None => self.due = self.tiers.earliest_retry().unwrap_or(now + FIRST_BACKOFF),
        }
    }

    fn show(&self) {
        let views = self.tiers.listed().map(|(tier, tracker)| TrackerView {
            origin: view::origin(&tracker.url),
            tier,
            last: self.outcomes.get(&tracker.url).cloned(),
        });
        self.announcing.show(self.job, views.collect());
    }
}

fn clamped(reply: &AnnounceReply) -> Duration {
    let wanted = reply.interval.max(reply.min_interval.unwrap_or_default());
    wanted.clamp(MIN_INTERVAL, MAX_INTERVAL)
}
