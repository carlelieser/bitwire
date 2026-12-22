//! How many connections a job runs, and which are too slow to keep
//! (ARCHITECTURE §7.2, steps 4 and 6).

use std::time::Instant;

use crate::Tuning;

/// Samples an added connection must run before its gain is judged.
const SETTLE_SAMPLES: u32 = 3;

/// The connection count. A count learned below the maximum probes upward,
/// one connection at a time, while each raises the total speed enough.
#[derive(Debug)]
pub(super) struct Adapt {
    pub target: usize,
    max: usize,
    phase: Phase,
}

#[derive(Debug)]
enum Phase {
    Probing {
        /// The total speed before the last added connection.
        baseline: Option<u64>,
        changed_at: Instant,
    },
    Settled,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Change {
    Add,
    Drop,
    Hold,
}

impl Adapt {
    pub fn new(start: usize, max: usize, now: Instant) -> Self {
        let max = max.max(1);
        let target = start.clamp(1, max);
        let phase = if target < max {
            Phase::Probing {
                baseline: None,
                changed_at: now,
            }
        } else {
            Phase::Settled
        };
        Self { target, max, phase }
    }

    /// Judges the last change once it has settled: keep adding while the
    /// total rises by `gain_percent`, else drop the last one and stop.
    pub fn observe(&mut self, total: u64, now: Instant, tuning: &Tuning) -> Change {
        let Phase::Probing { baseline, changed_at } = &mut self.phase else {
            return Change::Hold;
        };
        if now.saturating_duration_since(*changed_at) < tuning.sample_every * SETTLE_SAMPLES {
            return Change::Hold;
        }
        let has_gained = baseline.is_none_or(|before| {
            u128::from(total) * 100 >= u128::from(before) * u128::from(100 + tuning.gain_percent)
        });
        if !has_gained {
            self.target -= 1;
            self.phase = Phase::Settled;
            return Change::Drop;
        }
        if self.target >= self.max {
            self.phase = Phase::Settled;
            return Change::Hold;
        }
        *baseline = Some(total);
        *changed_at = now;
        self.target += 1;
        Change::Add
    }

    /// Probes upward again from the count it has, as after a limit that
    /// held the speeds down ends.
    pub fn probe_again(&mut self, now: Instant) {
        if self.target < self.max {
            self.phase = Phase::Probing {
                baseline: None,
                changed_at: now,
            };
        }
    }

    /// The server pushed back (429, 503): run no more than `running`, and
    /// stop probing.
    pub fn push_back(&mut self, running: usize) {
        self.target = running.clamp(1, self.target);
        self.phase = Phase::Settled;
    }
}

pub(super) fn median(speeds: &mut [u64]) -> Option<u64> {
    speeds.sort_unstable();
    speeds.get(speeds.len() / 2).copied()
}

pub(super) fn is_slow(speed: u64, median: u64, tuning: &Tuning) -> bool {
    u128::from(speed) * 100 < u128::from(median) * u128::from(tuning.slow_percent)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn later(start: Instant, seconds: u64) -> Instant {
        start + Duration::from_secs(seconds)
    }

    #[test]
    fn a_learned_count_probes_up_while_each_connection_helps() {
        let (tuning, start) = (Tuning::default(), Instant::now());
        let mut adapt = Adapt::new(2, 4, start);

        assert_eq!(
            adapt.observe(100, later(start, 1), &tuning),
            Change::Hold,
            "not settled yet"
        );
        assert_eq!(adapt.observe(100, later(start, 3), &tuning), Change::Add);
        assert_eq!(
            adapt.observe(150, later(start, 6), &tuning),
            Change::Add,
            "a third connection gained 50%"
        );
        assert_eq!(
            adapt.observe(152, later(start, 9), &tuning),
            Change::Drop,
            "a fourth gained under 5%"
        );
        assert_eq!(adapt.target, 3);
        assert_eq!(
            adapt.observe(500, later(start, 20), &tuning),
            Change::Hold,
            "settled"
        );
    }

    #[test]
    fn the_maximum_never_probes_and_push_back_lowers_it() {
        let (tuning, start) = (Tuning::default(), Instant::now());
        let mut adapt = Adapt::new(8, 8, start);

        assert_eq!(adapt.observe(100, later(start, 10), &tuning), Change::Hold);
        adapt.push_back(5);
        assert_eq!(adapt.target, 5);
        adapt.push_back(0);
        assert_eq!(adapt.target, 1, "at least one connection runs");
    }

    #[test]
    fn a_settled_count_probes_again_when_asked() {
        let (tuning, start) = (Tuning::default(), Instant::now());
        let mut adapt = Adapt::new(2, 4, start);
        assert_eq!(adapt.observe(100, later(start, 3), &tuning), Change::Add);
        assert_eq!(adapt.observe(101, later(start, 6), &tuning), Change::Drop);

        adapt.probe_again(later(start, 10));

        assert_eq!(adapt.observe(101, later(start, 13), &tuning), Change::Add);
        assert_eq!(adapt.target, 3);
    }

    #[test]
    fn slow_means_under_a_quarter_of_the_median() {
        let tuning = Tuning::default();
        assert_eq!(median(&mut [40, 10, 30, 20]), Some(30));
        assert!(is_slow(7, 30, &tuning));
        assert!(!is_slow(8, 30, &tuning));
    }
}
