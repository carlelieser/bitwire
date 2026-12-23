//! Fuzz target bodies for the core's torrent parsers; each checks a
//! property of what it accepts.

use bw_core::torrent::bencode::{decode, encode};
use bw_core::torrent::limits::DECODE;

/// What decodes encodes back to the same bytes: no value has a second
/// spelling.
pub fn bencode(data: &[u8]) {
    if let Ok(value) = decode(data, DECODE) {
        assert_eq!(encode(&value), data, "bencode did not round-trip");
    }
}
