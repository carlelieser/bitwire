/// Randomness the engine draws on, such as the jitter of a retry's backoff.
/// It is a port so that a test can make a run repeat exactly.
pub trait RandomPort: Send + Sync {
    /// A number in `[0, 1)`, evenly spread.
    fn fraction(&self) -> f64;
}
