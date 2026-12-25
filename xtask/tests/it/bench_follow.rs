//! Following a job to its end, on a clock the test moves and an engine it
//! plays: how long a run may take, and how it ends.

use std::time::Duration;

use xtask::measure::follow::{Clock, Progress, follow};
use xtask::measure::rpc::Job;
use xtask::measure::sampler::Usage;

/// Time that passes only when `follow` waits for it.
#[derive(Default)]
struct Moved(Duration);

impl Clock for Moved {
    fn elapsed(&self) -> Duration {
        self.0
    }

    fn wait_until(&mut self, at: Duration) {
        self.0 = self.0.max(at);
    }
}

/// A job that is in each of `states` in turn, 100 bytes further on each
/// poll, and the last state for ever; it gives up after 1000 polls so that
/// a `follow` that never stops fails the test instead of hanging it.
struct Script {
    states: Vec<&'static str>,
    polls: usize,
}

impl Script {
    fn new(states: &[&'static str]) -> Self {
        Self {
            states: states.to_vec(),
            polls: 0,
        }
    }
}

impl Progress for Script {
    fn poll(&mut self) -> Result<(Job, Usage), String> {
        assert!(self.polls < 1000, "follow polled a stuck job 1000 times");
        let state = self.states[self.polls.min(self.states.len() - 1)];
        self.polls += 1;
        let job = Job {
            state: state.to_owned(),
            completed_bytes: self.polls as u64 * 100,
        };
        Ok((job, Usage::default()))
    }
}

const LIMIT: Duration = Duration::from_secs(600);

#[test]
fn a_tick_each_second_until_the_job_completes() {
    let mut script = Script::new(&["running", "running", "complete"]);

    let ticks = follow(&mut script, &mut Moved::default(), LIMIT).expect("completes");

    let seen: Vec<(u64, u64)> = ticks
        .iter()
        .map(|tick| (tick.at.as_secs(), tick.completed))
        .collect();
    assert_eq!(seen, [(0, 100), (1, 200), (2, 300)]);
}

#[test]
fn a_job_that_never_completes_fails_at_the_limit() {
    let mut script = Script::new(&["running"]);

    let failed = follow(&mut script, &mut Moved::default(), Duration::from_secs(5)).expect_err("times out");

    assert!(failed.contains("had not completed after 5 s"), "{failed}");
    assert_eq!(script.polls, 6);
}

#[test]
fn a_job_that_fails_or_pauses_ends_the_run() {
    for state in ["failed", "paused"] {
        let mut script = Script::new(&["running", state]);

        let failed = follow(&mut script, &mut Moved::default(), LIMIT).expect_err("ends");

        assert_eq!(failed, format!("the job ended {state}"));
    }
}

#[test]
fn a_poll_that_fails_ends_the_run() {
    struct Broken;
    impl Progress for Broken {
        fn poll(&mut self) -> Result<(Job, Usage), String> {
            Err("job.get: timed out waiting for the engine".into())
        }
    }

    let failed = follow(&mut Broken, &mut Moved::default(), LIMIT).expect_err("fails");

    assert!(failed.contains("timed out"), "{failed}");
}
