//! The engine's randomness on a running system.

use bw_core::ports::RandomPort;

/// Draws on the thread's fast, non-cryptographic generator.
pub struct SystemRandom;

impl RandomPort for SystemRandom {
    fn fraction(&self) -> f64 {
        fastrand::f64()
    }
}
