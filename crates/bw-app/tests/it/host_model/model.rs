//! The model's state: the jobs it added, what it asked of the server, and
//! the calls it left running.

use std::collections::HashMap;
use std::time::Duration;

use bw_app::Settings;
use bw_core::api::settings::SettingsPatch;
use bw_core::ids::JobId;
use bw_core::ports::JobRecord;
use tokio::task::JoinHandle;
use tokio::time::Instant;

use super::coverage::Coverage;
use super::picks::Picks;
use crate::support::held_host::host_of;
use crate::support::hosted::{Hosted, capped};

/// Longer than any backoff or quiet period the model's answers start: its
/// three failures or delays leave each attempt's backoff under 4 s with
/// jitter, and a `Retry-After` is at most 4 s.
pub const TROUBLE_FOR: Duration = Duration::from_secs(10);

/// The two hosts the model's links are on; a redirect swaps them.
pub const HOSTS: [&str; 2] = ["example.com", "example.org"];

pub struct Job {
    pub id: JobId,
    /// The first segment of every link the job's requests go to.
    pub path: String,
    pub is_removed: bool,
}

/// What a `job.probe` the model sent answered.
pub enum Probed {
    Answered,
    Connections,
    Quiet,
}

pub struct Model {
    pub seed: u64,
    pub hosted: Hosted,
    pub picks: Picks,
    pub jobs: Vec<Job>,
    /// The connection limits now, per host and in all.
    pub limits: (usize, usize),
    /// Failures and `Retry-After`s left to answer; few enough that no job
    /// runs out of attempts.
    pub troubles: usize,
    /// When the model last failed, delayed, or redirected a request of
    /// each job, by path: for [`TROUBLE_FOR`] after, the job may wait on a
    /// timer of its own, a backoff or a quiet period.
    pub troubled: HashMap<String, Instant>,
    pub probes: Vec<JoinHandle<Probed>>,
    pub lookups: Vec<JoinHandle<()>>,
    /// Each `job.probe`'s host and path, in the order it was sent, since
    /// the host's limit was last lowered: that sends a probe holding the
    /// host's place while it waits for a global one to the back of the
    /// line (ARCHITECTURE §7.2).
    pub probed: Vec<(&'static str, String)>,
    /// Jobs paused or removed: their path, and how many requests had
    /// arrived by then.
    pub silenced: Vec<(String, usize)>,
    pub is_limited: bool,
    pub coverage: Coverage,
    next: usize,
    started: Instant,
}

impl Model {
    pub async fn start(seed: u64) -> Self {
        let mut picks = Picks(seed);
        let per_host = 1 + picks.below(2);
        let global = per_host + picks.below(2);
        let hosted = Hosted::seeded(settings((per_host, global)), seed).await;
        hosted.server.set_limits(per_host, global);
        Self {
            seed,
            hosted,
            picks,
            jobs: Vec::new(),
            limits: (per_host, global),
            troubles: 3,
            troubled: HashMap::new(),
            probes: Vec::new(),
            lookups: Vec::new(),
            probed: Vec::new(),
            silenced: Vec::new(),
            is_limited: false,
            coverage: Coverage::default(),
            next: 0,
            started: Instant::now(),
        }
    }

    /// A link no other request of the run uses, on a host the seed picks:
    /// its path, then the link.
    pub fn link(&mut self, kind: &str) -> (String, String) {
        self.next += 1;
        let host = self.picks.one(&HOSTS);
        let path = format!("/{kind}-{}/", self.next);
        let url = format!("https://{host}{path}file.bin");
        (path, url)
    }

    /// The jobs not removed, by place.
    pub fn live(&self) -> Vec<usize> {
        let is_live = |place: &usize| !self.jobs[*place].is_removed;
        (0..self.jobs.len()).filter(is_live).collect()
    }

    /// Requests open now for each job path and host.
    pub fn open(&self) -> HashMap<(String, String), usize> {
        let mut open = HashMap::new();
        for (url, count) in self.hosted.server.open_by_url() {
            let key = (path_of(&url).to_owned(), host_of(&url).to_owned());
            *open.entry(key).or_default() += count;
        }
        open
    }

    /// Sets the limits to `per_host` and `global`, the server's no lower
    /// than the engine's at any time, so a request the engine lets through
    /// as they change is never counted against the newer, lower ones.
    pub async fn resize_to(&mut self, per_host: usize, global: usize) {
        let (old_per_host, old_global) = self.limits;
        let server = &self.hosted.server;
        server.set_limits(per_host.max(old_per_host), global.max(old_global));
        let patch = SettingsPatch {
            connections_per_host: Some(u16::try_from(per_host).expect("small")),
            connections_global: Some(u16::try_from(global).expect("small")),
            ..SettingsPatch::default()
        };
        let patched = self
            .hosted
            .call(move |engine| async move { engine.patch_settings(&patch).await });
        patched.await.expect("patch");
        server.set_limits(per_host, global);
        if per_host < old_per_host {
            self.probed.clear();
        }
        self.limits = (per_host, global);
    }

    /// Job `id` as the engine has it now.
    pub async fn job(&self, id: JobId) -> JobRecord {
        let job = self
            .hosted
            .call(move |engine| async move { engine.job(id).await });
        job.await.expect("job exists")
    }

    /// Every request the server saw: its link, whether a probe, and when
    /// after the model started.
    pub fn arrived(&self) -> Vec<(String, bool, Duration)> {
        let arrived = self.hosted.server.arrived().into_iter();
        arrived
            .map(|held| (held.url, held.is_probe, held.at - self.started))
            .collect()
    }

    pub fn is_at_a_limit(&self) -> bool {
        let server = &self.hosted.server;
        let (per_host, global) = self.limits;
        let is_host_full = HOSTS.iter().any(|host| server.open_on(host) >= per_host);
        let open: usize = HOSTS.iter().map(|host| server.open_on(host)).sum();
        is_host_full || open >= global
    }
}

/// What the model's engine runs with under `limits`, per host and in all.
/// Backoffs of a second doubling to four, so a failure's jitter decides
/// when the job tries again, and the seeded jitter is part of the run.
pub fn settings(limits: (usize, usize)) -> Settings {
    Settings {
        sidecar_discovery: true,
        retry_base: Duration::from_secs(1),
        retry_cap: Duration::from_secs(4),
        ..capped(limits.0, limits.1)
    }
}

/// The first segment of `url`'s path, with its slashes: `/job-3/`.
pub fn path_of(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let path = rest.find('/').map_or("", |start| &rest[start..]);
    let end = path[1..].find('/').map_or(path.len(), |end| end + 2);
    &path[..end]
}
