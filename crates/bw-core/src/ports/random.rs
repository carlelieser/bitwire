/// A port so a test can make a run repeat exactly.
pub trait RandomPort: Send + Sync {
    fn fraction(&self) -> f64;
}
