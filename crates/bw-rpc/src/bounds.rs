//! What one call takes and one message holds (ARCHITECTURE §9.2).

use bw_core::api::MAX_FRAME_LEN;
use bw_core::api::add::MAX_ADD_ROWS;
use bw_core::api::listing::Listing;

use crate::OUTBOUND_BUFFER;

/// The server's bounds; [`Bounds::default`] is the engine's, which every
/// client relies on. Smaller ones let a test reach each bound with a few
/// jobs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    /// The most inputs one `job.add` takes.
    pub max_add_rows: usize,
    /// How much of what a call added a result lists.
    pub listing: Listing,
    /// The largest message the server writes; a reply past it is answered
    /// with an error, and a notification past it becomes `events.resync`.
    pub max_message_bytes: usize,
    /// How many messages a connection holds while its peer does not read.
    pub outbound_messages: usize,
}

impl Default for Bounds {
    fn default() -> Self {
        Self {
            max_add_rows: MAX_ADD_ROWS,
            listing: Listing::default(),
            max_message_bytes: MAX_FRAME_LEN,
            outbound_messages: OUTBOUND_BUFFER,
        }
    }
}
