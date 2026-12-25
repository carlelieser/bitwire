//! Following a job to its end: a tick each second, and a limit on how long
//! it may take. The job and the clock are traits, so a test runs it on a
//! clock it moves itself.

use std::time::{Duration, Instant};

use super::rpc::Job;
use super::sampler::Usage;
use super::verdict::Tick;

/// Time since a run began, and a way to let it pass.
pub trait Clock {
    fn elapsed(&self) -> Duration;
    /// Returns once `elapsed` is at least `at`.
    fn wait_until(&mut self, at: Duration);
}

/// What one poll of the engine reads: the job, and the engine's usage.
pub trait Progress {
    fn poll(&mut self) -> Result<(Job, Usage), String>;
}

/// The wall clock, from when it was made.
pub struct Wall(Instant);

impl Wall {
    pub fn start() -> Self {
        Self(Instant::now())
    }
}

impl Clock for Wall {
    fn elapsed(&self) -> Duration {
        self.0.elapsed()
    }

    fn wait_until(&mut self, at: Duration) {
        std::thread::sleep(at.saturating_sub(self.elapsed()));
    }
}

/// Time between ticks.
pub const POLL: Duration = Duration::from_secs(1);

/// A tick each second from the first poll until the job completes; fails
/// if the job ends any other way or has not completed after `limit`.
pub fn follow(
    progress: &mut impl Progress,
    clock: &mut impl Clock,
    limit: Duration,
) -> Result<Vec<Tick>, String> {
    let mut ticks = Vec::new();
    loop {
        let (job, usage) = progress.poll()?;
        let at = clock.elapsed();
        ticks.push(Tick {
            at,
            completed: job.completed_bytes,
            usage,
        });
        match job.state.as_str() {
            "complete" => return Ok(ticks),
            "failed" | "paused" => return Err(format!("the job ended {}", job.state)),
            _ if at >= limit => {
                let done = job.completed_bytes;
                return Err(format!(
                    "the job had not completed after {} s ({done} bytes done)",
                    limit.as_secs()
                ));
            }
            _ => clock.wait_until(POLL * u32::try_from(ticks.len()).unwrap_or(u32::MAX)),
        }
    }
}
