//! When this process started, for launch timing (NFR-P6, #329).

use std::sync::OnceLock;
use std::time::{Duration, Instant};

static START: OnceLock<Instant> = OnceLock::new();

pub fn mark_start() {
    let _ = START.set(Instant::now());
}

pub fn elapsed_ms() -> Option<u64> {
    elapsed_ms_since(*START.get()?, Instant::now())
}

pub(crate) fn elapsed_ms_since(start: Instant, now: Instant) -> Option<u64> {
    u64::try_from(now.duration_since(start).as_millis()).ok()
}

#[cfg(test)]
mod tests {
    use super::{elapsed_ms_since, mark_start};
    use std::time::{Duration, Instant};

    #[test]
    fn elapsed_is_measured_from_the_given_start() {
        let start = Instant::now();
        let now = start + Duration::from_millis(250);
        assert_eq!(elapsed_ms_since(start, now), Some(250));
    }

    #[test]
    fn a_now_at_the_start_is_zero() {
        let start = Instant::now();
        assert_eq!(elapsed_ms_since(start, start), Some(0));
    }

    #[test]
    fn mark_start_can_be_taken_once() {
        mark_start();
        mark_start();
    }
}
