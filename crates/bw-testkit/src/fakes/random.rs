use std::sync::atomic::{AtomicU64, Ordering};

use bw_core::ports::RandomPort;

/// SplitMix64 from a seed: the same seed gives the same numbers on every
/// machine.
#[derive(Debug, Default)]
pub struct SeededRandom {
    state: AtomicU64,
}

impl SeededRandom {
    pub fn new(seed: u64) -> Self {
        Self {
            state: AtomicU64::new(seed),
        }
    }

    fn next(&self) -> u64 {
        let step = 0x9e37_79b9_7f4a_7c15;
        let mut mixed = self.state.fetch_add(step, Ordering::SeqCst).wrapping_add(step);
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    }
}

impl RandomPort for SeededRandom {
    fn fraction(&self) -> f64 {
        // The top 53 bits, the precision of an f64's fraction.
        (self.next() >> 11) as f64 / (1_u64 << 53) as f64
    }
}
