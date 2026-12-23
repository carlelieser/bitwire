//! Jobs on two hosts arrive, pause, resume, and see requests fail in an
//! order a seed picks; whatever the order, no host and no engine ever has
//! more requests open than its limit, and every job completes.

use bw_core::ids::JobId;
use bw_core::job::State;

use crate::support::hosted::{Hosted, capped};
use crate::support::idle;

const SEEDS: u64 = 24;
const STEPS: usize = 40;
const URLS: [&str; 4] = [
    "https://example.com/a/file.bin",
    "https://example.com/b/file.bin",
    "https://example.org/c/file.bin",
    "https://example.org/d/file.bin",
];

/// SplitMix64: the same seed picks the same order on every machine.
struct Picks(u64);

impl Picks {
    fn below(&mut self, bound: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^= mixed >> 31;
        usize::try_from(mixed % bound as u64).expect("below a usize")
    }
}

/// How often each kind of step ran, over every seed.
#[derive(Debug, Default)]
struct Coverage {
    served: usize,
    failed: usize,
    /// Pauses of a job that had no request open: it was waiting in line.
    paused_waiting: usize,
    resumed: usize,
    /// Steps that found a host or the engine with every connection taken.
    at_a_limit: usize,
}

struct Run {
    hosted: Hosted,
    picks: Picks,
    ids: Vec<JobId>,
    /// Failures left to inject; few enough that no job runs out of attempts.
    failures: usize,
    limits: (usize, usize),
}

impl Run {
    async fn step(&mut self, coverage: &mut Coverage) {
        idle().await;
        let held = self.hosted.server.held();
        coverage.at_a_limit += usize::from(self.is_at_a_limit());
        match self.picks.below(4) {
            0 if self.ids.len() < URLS.len() => {
                let url = URLS[self.ids.len()];
                self.ids.push(self.hosted.add(url).await);
            }
            1 if !self.ids.is_empty() => self.pause_or_resume(coverage).await,
            2 if !held.is_empty() && self.failures > 0 => {
                self.failures -= 1;
                coverage.failed += 1;
                self.hosted.server.fail(held[self.picks.below(held.len())].id);
            }
            _ if !held.is_empty() => {
                coverage.served += 1;
                self.hosted.server.serve(held[self.picks.below(held.len())].id);
            }
            _ => {}
        }
    }

    fn is_at_a_limit(&self) -> bool {
        let held = self.hosted.server.held();
        let (per_host, global) = self.limits;
        let on = |host: &str| held.iter().filter(|held| held.url.contains(host)).count();
        let is_host_full = on("example.com") == per_host || on("example.org") == per_host;
        is_host_full || held.len() == global
    }

    async fn pause_or_resume(&mut self, coverage: &mut Coverage) {
        let id = self.ids[self.picks.below(self.ids.len())];
        let url = URLS[self.ids.iter().position(|known| *known == id).expect("known")];
        let job = self.hosted.engine.job(id).await.expect("job exists");
        if matches!(job.state, State::Paused { .. }) {
            self.hosted.engine.resume(id).await.expect("resume");
            coverage.resumed += 1;
            return;
        }
        let is_waiting = !self.hosted.server.held().iter().any(|held| held.url == url);
        if self.hosted.engine.pause(id).await.is_ok() && is_waiting && job.state != State::Complete {
            coverage.paused_waiting += 1;
        }
    }

    /// Adds the jobs not added yet, resumes every paused one, and serves
    /// every request until each completes.
    async fn finish(&mut self) {
        while self.ids.len() < URLS.len() {
            self.ids.push(self.hosted.add(URLS[self.ids.len()]).await);
        }
        for id in &self.ids {
            let job = self.hosted.engine.job(*id).await.expect("job exists");
            if matches!(job.state, State::Paused { .. }) {
                self.hosted.engine.resume(*id).await.expect("resume");
            }
        }
        self.hosted.serve_until_complete(&self.ids).await;
    }
}

#[tokio::test(start_paused = true)]
async fn no_order_of_arrivals_pauses_and_failures_exceeds_a_limit_or_strands_a_job() {
    let mut coverage = Coverage::default();
    for seed in 0..SEEDS {
        let mut picks = Picks(seed);
        let per_host = 1 + picks.below(2);
        let global = per_host + picks.below(2);
        let mut run = Run {
            hosted: Hosted::start(capped(per_host, global)).await,
            picks,
            ids: Vec::new(),
            failures: 3,
            limits: (per_host, global),
        };
        for _ in 0..STEPS {
            run.step(&mut coverage).await;
        }
        run.finish().await;

        let (peak_per_host, peak) = run.hosted.server.peaks();
        assert!(
            peak_per_host <= per_host,
            "seed {seed}: {peak_per_host} open on a host"
        );
        assert!(peak <= global, "seed {seed}: {peak} open in all");
    }

    let Coverage {
        served,
        failed,
        paused_waiting,
        resumed,
        at_a_limit,
    } = coverage;
    let counts = [served, failed, paused_waiting, resumed, at_a_limit];
    assert!(counts.iter().all(|count| *count > 0), "{coverage:?}");
}
