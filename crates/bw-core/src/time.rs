//! Wall-clock instants. Reading the clock is a port; the core only carries values.

/// Seconds since the Unix epoch, the resolution of HTTP dates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Timestamp(pub i64);
