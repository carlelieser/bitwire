/// What the operating system says about the network (ARCHITECTURE §6).
pub trait NetEnvPort: Send + Sync {
    /// Whether the machine has a route to the internet. A job's network
    /// failures count as retries only while this is true (FEATURES F-2.3).
    fn is_online(&self) -> bool;
    /// Whether the connection in use is metered, so a seeding torrent
    /// pauses (FEATURES F-2.10). A system that cannot tell is not metered.
    fn is_metered(&self) -> bool {
        false
    }
}
