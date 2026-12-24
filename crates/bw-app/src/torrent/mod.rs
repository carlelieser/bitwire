//! Torrent jobs (FEATURES F-2.10, ARCHITECTURE §6.3): adding them, and
//! what makes two of them the same torrent.

mod add;
mod announce;
mod refusal;
mod run;
mod same;

pub use add::{NewTorrent, TorrentSource};
pub(crate) use add::{TorrentRow, magnet_row};
pub(crate) use announce::Announcing;
pub use announce::{TrackerOutcome, TrackerView};
pub use refusal::TorrentRefusal;
pub(crate) use run::{PartPlace, TorrentData, data_of, store_bound};
pub(crate) use same::{hashes_of, is_same_input};
