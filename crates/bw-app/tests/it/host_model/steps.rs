//! What the model does in a step: add, pause, resume, or remove a job;
//! answer a held request; look up a sidecar or call `job.probe` on a task
//! of its own; restart the engine; resize its limits; or set or lift the
//! global speed limit; or let up to 4 s of paused time pass.

use std::time::Duration;

use bw_app::{AppError, Data};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::request::RequestContext;
use tokio::time::Instant;

use super::model::{Job, Model, Probed, path_of, settings};
use crate::support::held_host::host_of;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Add,
    PauseOrResume,
    Serve,
    Fail,
    Busy,
    Redirect,
    Lookup,
    Probe,
    Remove,
    Restart,
    Resize,
    Limit,
    Wait,
}

/// How often the model picks each step.
pub const WEIGHTS: [(Kind, usize); 13] = [
    (Kind::Serve, 10),
    (Kind::Add, 3),
    (Kind::PauseOrResume, 3),
    (Kind::Fail, 1),
    (Kind::Busy, 1),
    (Kind::Redirect, 1),
    (Kind::Lookup, 1),
    (Kind::Probe, 2),
    (Kind::Remove, 1),
    (Kind::Restart, 1),
    (Kind::Resize, 1),
    (Kind::Limit, 1),
    (Kind::Wait, 2),
];

/// How long `job.probe` waits for a connection before it answers that
/// every one is in use (FEATURES F-5.1).
const PROBE_WAIT: Duration = Duration::from_secs(5);

/// The most jobs the model keeps, removed ones aside.
const MOST_JOBS: usize = 5;

impl Model {
    pub async fn act(&mut self, kind: Kind) {
        match kind {
            Kind::Add => self.add().await,
            Kind::PauseOrResume => self.pause_or_resume().await,
            Kind::Serve | Kind::Fail | Kind::Busy | Kind::Redirect => self.answer(kind),
            Kind::Lookup => self.look_up(),
            Kind::Probe => self.probe(),
            Kind::Remove => self.remove().await,
            Kind::Restart => self.restart().await,
            Kind::Resize => {
                let (per_host, global) = (1 + self.picks.below(3), 1 + self.picks.below(4));
                self.resize_to(per_host, global).await;
                self.coverage.resized += 1;
            }
            Kind::Limit => self.toggle_limit().await,
            Kind::Wait => {
                // From a sixth of a probe's wait to twice it, so some waits
                // outlast a probe and some do not.
                let sixths = u32::try_from(1 + self.picks.below(12)).expect("small");
                self.hosted.pass(PROBE_WAIT * sixths / 6).await;
                self.coverage.waited += 1;
            }
        }
    }

    async fn add(&mut self) {
        if self.live().len() >= MOST_JOBS {
            return;
        }
        let (path, url) = self.link("job");
        let id = self.hosted.add(&url).await;
        self.jobs.push(Job {
            id,
            path,
            is_removed: false,
        });
        self.coverage.added += 1;
    }

    async fn pause_or_resume(&mut self) {
        let Some(place) = self.pick_live() else { return };
        let (id, path) = (self.jobs[place].id, self.jobs[place].path.clone());
        let job = self.job(id).await;
        if matches!(job.state, State::Paused { .. }) {
            self.check_silence(&path);
            let resumed = self
                .hosted
                .call(move |engine| async move { engine.resume(id).await });
            resumed.await.expect("resume");
            self.coverage.resumed += 1;
            return;
        }
        let is_waiting = !self.open().keys().any(|(open, _)| *open == path);
        let paused = self
            .hosted
            .call(move |engine| async move { engine.pause(id).await });
        if paused.await.is_ok() {
            self.silenced.push((path, self.hosted.server.arrived().len()));
            let is_paused_waiting = is_waiting && job.state != State::Complete;
            self.coverage.paused_waiting += usize::from(is_paused_waiting);
        }
    }

    /// Answers a held request as `kind` says; a failure once none are
    /// left to give is served instead.
    fn answer(&mut self, kind: Kind) {
        let held = self.hosted.server.held();
        if held.is_empty() {
            return;
        }
        let request = held[self.picks.below(held.len())].clone();
        let is_trouble = matches!(kind, Kind::Fail | Kind::Busy);
        let kind = if is_trouble && self.troubles == 0 {
            Kind::Serve
        } else {
            kind
        };
        if kind != Kind::Serve {
            let path = path_of(&request.url).to_owned();
            self.troubled.insert(path, Instant::now());
        }
        let seconds = u64::try_from(1 + self.picks.below(4)).expect("a few seconds");
        let server = &self.hosted.server;
        match kind {
            Kind::Fail => server.fail(request.id),
            Kind::Busy => server.busy(request.id, Duration::from_secs(seconds)),
            Kind::Redirect => server.redirect(request.id),
            _ => server.serve(request.id),
        }
        self.troubles -= usize::from(is_trouble && kind != Kind::Serve);
        let coverage = &mut self.coverage;
        let count = match kind {
            Kind::Fail => &mut coverage.failed,
            Kind::Busy => &mut coverage.busied,
            Kind::Redirect => &mut coverage.redirected,
            _ => &mut coverage.served,
        };
        *count += 1;
    }

    fn look_up(&mut self) {
        let (_, url) = self.link("side");
        let engine = self.hosted.engine.clone();
        let input = Locator::parse(&url).expect("test URL");
        let lookup = async move {
            engine.published_checksum(&input).await;
        };
        self.lookups.push(tokio::spawn(lookup));
        self.coverage.lookups += 1;
    }

    fn probe(&mut self) {
        let (path, url) = self.link("probe");
        let host = if host_of(&url) == "example.com" {
            "example.com"
        } else {
            "example.org"
        };
        self.probed.push((host, path));
        let engine = self.hosted.engine.clone();
        let input = Locator::parse(&url).expect("test URL");
        let probing = async move {
            match engine.probe(input, RequestContext::default()).await {
                Err(AppError::ConnectionsInUse(_)) => Probed::Connections,
                Err(AppError::HostBusy(_)) => Probed::Quiet,
                _ => Probed::Answered,
            }
        };
        self.probes.push(tokio::spawn(probing));
    }

    async fn remove(&mut self) {
        let Some(place) = self.pick_live() else { return };
        let id = self.jobs[place].id;
        let removed = self
            .hosted
            .call(move |engine| async move { engine.remove(id, Data::KeepFinished).await });
        removed.await.expect("remove");
        self.jobs[place].is_removed = true;
        let path = self.jobs[place].path.clone();
        self.silenced.push((path, self.hosted.server.arrived().len()));
        self.coverage.removed += 1;
    }

    /// Restarts the engine once the calls the model left running on it
    /// end, as a quit ends them.
    async fn restart(&mut self) {
        self.drop_calls().await;
        self.hosted.restart(settings(self.limits)).await;
        self.coverage.restarted += 1;
    }

    /// Ends every `job.probe` and lookup still running, as a client
    /// hanging up does; each probe that answered counts.
    pub async fn drop_calls(&mut self) {
        for lookup in std::mem::take(&mut self.lookups) {
            lookup.abort();
            drop(self.hosted.join(lookup).await);
        }
        for probe in std::mem::take(&mut self.probes) {
            probe.abort();
            if let Ok(probed) = self.hosted.join(probe).await {
                self.count(&probed);
            }
        }
    }

    pub fn count(&mut self, probed: &Probed) {
        let coverage = &mut self.coverage;
        let count = match probed {
            Probed::Answered => &mut coverage.probes_answered,
            Probed::Connections => &mut coverage.probes_busy,
            Probed::Quiet => &mut coverage.probes_quiet,
        };
        *count += 1;
    }

    async fn toggle_limit(&mut self) {
        let limit = if self.is_limited { None } else { Some(256 * 1024) };
        let set = self
            .hosted
            .call(move |engine| async move { engine.set_download_limit(limit).await });
        set.await.expect("limit");
        self.is_limited = !self.is_limited;
        self.coverage.limited += 1;
    }

    fn pick_live(&mut self) -> Option<usize> {
        let live = self.live();
        (!live.is_empty()).then(|| live[self.picks.below(live.len())])
    }
}
