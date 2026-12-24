//! How much one result lists (ARCHITECTURE §9.2).

use bw_core::api::listing::Listing;

/// The server's bounds; [`Bounds::default`] is the engine's, which every
/// client relies on. Smaller ones let a test reach each bound with a few
/// jobs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bounds {
    /// How much of what a call changed a result lists.
    pub listing: Listing,
}
