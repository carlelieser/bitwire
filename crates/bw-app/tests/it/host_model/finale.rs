//! How a run ends: the calls left running answer, every `job.probe` came
//! in its turn, every job left completes, no request broke a limit or a
//! quiet period, and with every permit back, fresh jobs fill each cap
//! exactly.

use std::time::Duration;

use bw_core::job::State;
use tokio::task::JoinHandle;

use super::model::{HOSTS, Model, path_of};

/// How many tenths of a second, on paused time, the calls left running
/// may take to end once every request is served: past a probe's wait.
const SETTLING: usize = 100;

/// Fresh hosts, so nothing learned about the model's hosts holds a job at
/// fewer connections than it may run.
const FILLING: [&str; 3] = [
    "https://example.net/final-1/file.bin",
    "https://example.net/final-2/file.bin",
    "https://example.info/final-3/file.bin",
];

impl Model {
    pub async fn finish(&mut self) {
        self.settle_calls().await;
        self.check_probe_turns();
        self.complete().await;
        let breaches = self.hosted.server.breaches();
        assert!(breaches.is_empty(), "seed {}: {breaches:?}", self.seed);
        self.check_filled().await;
        let breaches = self.hosted.server.breaches();
        assert!(breaches.is_empty(), "seed {}: {breaches:?}", self.seed);
    }

    /// Serves every request until each call the model left running ends.
    async fn settle_calls(&mut self) {
        for _ in 0..SETTLING {
            let is_settled = self.probes.iter().all(JoinHandle::is_finished);
            if is_settled && self.lookups.iter().all(JoinHandle::is_finished) {
                break;
            }
            for held in self.hosted.server.held() {
                self.hosted.server.serve(held.id);
            }
            self.hosted.pass(Duration::from_millis(100)).await;
        }
        for probe in std::mem::take(&mut self.probes) {
            let probed = self.hosted.join(probe).await.expect("the probe ends");
            self.count(&probed);
        }
        for lookup in std::mem::take(&mut self.lookups) {
            self.hosted.join(lookup).await.expect("the lookup ends");
        }
    }

    /// The `job.probe` requests on each host arrived in the order they
    /// were sent: each waited behind those sent before it, while the
    /// host's limit was not lowered.
    fn check_probe_turns(&mut self) {
        let arrived = self.hosted.server.arrived();
        for host in HOSTS {
            let on_host = self.probed.iter().filter(|(on, _)| *on == host);
            let sent: Vec<&str> = on_host.map(|(_, path)| path.as_str()).collect();
            let on_host = arrived.iter().filter(|held| held.host() == host);
            let paths = on_host.map(|held| path_of(&held.url));
            let came: Vec<&str> = paths.filter(|path| sent.contains(path)).collect();
            let mut order = sent.iter();
            let is_in_turn = came.iter().all(|path| order.any(|turn| turn == path));
            assert!(
                is_in_turn,
                "seed {}: on {host}, sent {sent:?}, came {came:?}",
                self.seed
            );
            self.coverage.in_turn += came.len().saturating_sub(1);
        }
    }

    /// Resumes every paused job, then serves every request until each job
    /// not removed completes; a removed job sent nothing meanwhile.
    async fn complete(&mut self) {
        let mut ids = Vec::new();
        for place in self.live() {
            let (id, path) = (self.jobs[place].id, self.jobs[place].path.clone());
            let job = self.job(id).await;
            if matches!(job.state, State::Paused { .. }) {
                self.check_silence(&path);
                let resumed = self
                    .hosted
                    .call(move |engine| async move { engine.resume(id).await });
                resumed.await.expect("resume");
            }
            ids.push(id);
        }
        self.hosted.serve_until_complete(&ids).await;
        let removed: Vec<String> = self.silenced.iter().map(|(path, _)| path.clone()).collect();
        for path in removed {
            self.check_silence(&path);
        }
    }

    /// With every job removed, fresh jobs that want more connections than
    /// the caps allow hold exactly as many as each cap allows, as each
    /// cap is resized: every permit came back, and none is spare.
    async fn check_filled(&mut self) {
        for place in self.live() {
            let id = self.jobs[place].id;
            let removed = self
                .hosted
                .call(move |engine| async move { engine.remove(id, bw_app::Data::KeepFinished).await });
            removed.await.expect("remove");
        }
        let lifted = self
            .hosted
            .call(|engine| async move { engine.set_download_limit(None).await });
        lifted.await.expect("lift");
        self.resize_to(2, 3).await;
        for url in FILLING {
            self.hosted.add(url).await;
        }
        for url in FILLING {
            let probe = self.hosted.held_of(url).await;
            self.hosted.server.serve(probe.id);
        }
        self.hosted.settled().await;
        let (net, info) = self.filled();
        let is_full = net + info == 3 && net <= 2 && info <= 2;
        assert!(
            is_full,
            "seed {}: {net} and {info} open under 2 a host, 3 in all",
            self.seed
        );
        self.resize_to(2, 64).await;
        self.hosted.settled().await;
        assert_eq!(self.filled(), (2, 2), "seed {}: open under 2 a host", self.seed);
        self.resize_to(3, 64).await;
        self.hosted.settled().await;
        assert_eq!(self.filled(), (3, 2), "seed {}: open under 3 a host", self.seed);
    }

    fn filled(&self) -> (usize, usize) {
        let server = &self.hosted.server;
        (server.open_on("example.net"), server.open_on("example.info"))
    }
}
