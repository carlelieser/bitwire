//! Every metric is lower-is-better.

use std::time::{Duration, Instant};

const SAMPLES: usize = 7;

pub fn report(name: &str, value: f64, unit: &str) {
    let line = serde_json::json!({ "name": name, "value": value, "unit": unit });
    println!("BENCH {line}");
}

pub fn per_iteration(name: &str, iterations: u32, mut work: impl FnMut()) {
    work();
    let median = median_of(|| {
        let started = Instant::now();
        for _ in 0..iterations {
            work();
        }
        started.elapsed() / iterations
    });
    report(name, median.as_secs_f64() * 1e9, "ns/op");
}

/// `work` times itself, so setup can be excluded.
pub fn per_run(name: &str, mut work: impl FnMut() -> Duration) {
    let median = median_of(&mut work);
    report(name, median.as_secs_f64() * 1e3, "ms");
}

fn median_of(mut sample: impl FnMut() -> Duration) -> Duration {
    let mut samples: Vec<Duration> = (0..SAMPLES).map(|_| sample()).collect();
    samples.sort();
    samples[SAMPLES / 2]
}
