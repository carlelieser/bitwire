//! What the model checks as it goes: no job takes another connection on a
//! host while a job there that wants one holds none, and a paused or
//! removed job sends nothing.

use bw_core::job::State;
use tokio::time::Instant;

use super::model::{Model, TROUBLE_FOR, path_of};

/// Who held no connection while wanting one as a step began, and how many
/// requests had arrived by then.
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

    /// The jobs, by path and host, that want a connection and hold none:
    /// `Active`, with no request open, none of theirs failed, delayed, or
    /// redirected lately, and their host not quiet.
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
            let state = self.hosted.engine.job(id).await.expect("job exists").state;
            if state == State::Active && !self.hosted.server.is_quiet(&host) {
                starving.push((path, host));
            }
        }
        starving
    }

    /// Whether the model failed, delayed, or redirected a request of the
    /// job at `path` within [`TROUBLE_FOR`], so it may wait on a timer of
    /// its own.
    fn is_troubled(&self, path: &str) -> bool {
        let troubled = self.troubled.get(path);
        troubled.is_some_and(|at| Instant::now() < *at + TROUBLE_FOR)
    }

    /// FEATURES F-2.1: a job that started the step wanting a connection on
    /// a host and holding none, and ended it so, saw no other job there
    /// send a request while holding another.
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

    /// A paused or removed job sent nothing since; a resumed one no longer
    /// needs to.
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
