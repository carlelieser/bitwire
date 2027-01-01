use bw_core::job::State;
use tokio::time::Instant;

use super::model::{Model, TROUBLE_FOR, path_of};

pub struct Snapshot {
    arrived: usize,
    starving: Vec<(String, String)>,
}

impl Model {
    pub async fn snapshot(&mut self) -> Snapshot {
        Snapshot {
            arrived: self.hosted.server.arrived().len(),
            starving: self.starving().await,
        }
    }

    async fn starving(&mut self) -> Vec<(String, String)> {
        let open = self.open();
        let arrived = self.hosted.server.arrived();
        let mut starving = Vec::new();
        for place in self.live() {
            let (id, path) = (self.jobs[place].id, self.jobs[place].path.clone());
            if open.keys().any(|(held, _)| *held == path) || self.is_troubled(&path) {
                continue;
            }
            let last = arrived.iter().rev().find(|held| path_of(&held.url) == path);
            let Some(host) = last.map(|held| held.host().to_owned()) else {
                continue;
            };
            let state = self.job(id).await.status.state;
            if state == State::Active && !self.hosted.server.is_quiet(&host) {
                starving.push((path, host));
            }
        }
        starving
    }

    /// Such a job may wait on a timer of its own.
    fn is_troubled(&self, path: &str) -> bool {
        let troubled = self.troubled.get(path);
        troubled.is_some_and(|at| Instant::now() < *at + TROUBLE_FOR)
    }

    pub async fn check_turns(&mut self, before: &Snapshot) {
        let after = self.starving().await;
        let open = self.open();
        let arrived = self.hosted.server.arrived();
        for (path, host) in before.starving.iter().filter(|starving| after.contains(starving)) {
            self.coverage.starving += 1;
            for sent in &arrived[before.arrived..] {
                let rival = path_of(&sent.url);
                let is_rival = sent.host() == host && rival != path && rival.starts_with("/job-");
                let holding = open
                    .get(&(rival.to_owned(), host.clone()))
                    .copied()
                    .unwrap_or_default();
                assert!(
                    !is_rival || holding < 2,
                    "seed {}: {} took another connection on {host} while {path} held none",
                    self.seed,
                    sent.url
                );
            }
        }
    }

    pub fn check_silence(&mut self, path: &str) {
        let arrived = self.hosted.server.arrived();
        for (silent, from) in self.silenced.iter().filter(|(silent, _)| silent == path) {
            let sent = arrived[*from..].iter().find(|held| path_of(&held.url) == silent);
            assert!(
                sent.is_none(),
                "seed {}: {sent:?} came while its job was paused or removed",
                self.seed
            );
        }
        self.silenced.retain(|(silent, _)| silent != path);
    }
}
