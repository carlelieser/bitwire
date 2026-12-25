//! What one call takes and one message holds (ARCHITECTURE §9.2).

use bw_core::api::MAX_FRAME_LEN;
use bw_core::api::add::MAX_ADD_ROWS;
use bw_core::api::listing::Listing;

use crate::OUTBOUND_BUFFER;

/// [`Bounds::default`] is the engine's, which every client relies on; smaller
/// ones let a test reach each bound with a few jobs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    pub max_add_rows: usize,
    pub listing: Listing,
    /// A reply past it is answered with an error, and a notification past it
    /// becomes `events.resync`.
    pub max_message_bytes: usize,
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
