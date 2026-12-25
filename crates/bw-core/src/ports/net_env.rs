pub trait NetEnvPort: Send + Sync {
    /// A job's network failures count as retries only while this is true.
    fn is_online(&self) -> bool;
    /// A metered connection pauses seeding; a system that cannot tell is not metered.
    fn is_metered(&self) -> bool {
        false
    }
}
