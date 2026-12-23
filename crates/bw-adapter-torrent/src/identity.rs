//! What Bitwire calls itself to peers and trackers (FEATURES F-2.10
//! "Peer identity"), built from the crate's version at build time.

/// The peer id's first 8 bytes for this build, as `-BV0300-` for 0.3.0;
/// libtorrent adds 12 random characters each time a session starts.
pub const PEER_ID_PREFIX: &str = match std::str::from_utf8(&PREFIX) {
    Ok(prefix) => prefix,
    Err(_) => panic!("the peer id prefix is ASCII"),
};

/// The client name of the extension handshake.
pub const CLIENT_NAME: &str = concat!("Bitwire ", env!("CARGO_PKG_VERSION"));

/// The `User-Agent` of HTTP announces.
pub const USER_AGENT: &str = concat!("Bitwire/", env!("CARGO_PKG_VERSION"));

const PREFIX: [u8; 8] = match peer_id_prefix(env!("CARGO_PKG_VERSION")) {
    Some(prefix) => prefix,
    None => panic!("a version part is past 35, which one peer id character cannot hold"),
};

/// The prefix for `version` (`major.minor.patch`, then an optional
/// `-pre-release` and `+build`): `-BV`, one character per part (`0`–`9`,
/// then `A`–`Z`), `0` for a release or `Z` for a pre-release, and `-`.
/// `None` when a part is not a number from 0 to 35.
pub const fn peer_id_prefix(version: &str) -> Option<[u8; 8]> {
    let bytes = version.as_bytes();
    let mut prefix = *b"-BV0000-";
    let mut part = 0;
    let mut value: u32 = 0;
    let mut digits = 0;
    let mut index = 0;
    while index <= bytes.len() {
        let byte = if index < bytes.len() { bytes[index] } else { b'.' };
        let is_end_of_part = byte == b'.' || byte == b'-' || byte == b'+';
        if byte.is_ascii_digit() {
            value = value * 10 + (byte - b'0') as u32;
            digits += 1;
            if value > 35 {
                return None;
            }
        } else if is_end_of_part {
            match digit(value) {
                Some(character) if digits > 0 && part < 3 => prefix[3 + part] = character,
                _ => return None,
            }
            part += 1;
            if part == 3 {
                prefix[6] = if byte == b'-' { b'Z' } else { b'0' };
                return if byte == b'.' && index < bytes.len() {
                    None
                } else {
                    Some(prefix)
                };
            }
            value = 0;
            digits = 0;
        } else {
            return None;
        }
        index += 1;
    }
    None
}

/// One version part as libtorrent's `decode_digit` reads it.
const fn digit(value: u32) -> Option<u8> {
    match value {
        0..=9 => Some(b'0' + value as u8),
        10..=35 => Some(b'A' + (value - 10) as u8),
        _ => None,
    }
}
