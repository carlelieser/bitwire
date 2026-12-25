//! When two inputs name one torrent (FEATURES F-2.10, "One input per
//! torrent"): their magnet links share a hash, as both hashes of a
//! torrent hash its one info dictionary.

use bw_core::locator::Locator;
use bw_core::torrent::{InfoHashes, Magnet};

/// The hashes a torrent job's input names; `None` for any other input.
pub(crate) fn hashes_of(input: &Locator) -> Option<InfoHashes> {
    let Locator::Magnet(magnet) = input else {
        return None;
    };
    Magnet::parse(magnet.as_str())
        .ok()
        .map(|magnet| magnet.info_hashes)
}

/// Whether `one` and `other` are the same download: equal inputs, or
/// magnet links that share a hash.
pub(crate) fn is_same_input(one: &Locator, other: &Locator) -> bool {
    match (hashes_of(one), hashes_of(other)) {
        (Some(one), Some(other)) => one.shares_a_hash(&other),
        _ => one == other,
    }
}
