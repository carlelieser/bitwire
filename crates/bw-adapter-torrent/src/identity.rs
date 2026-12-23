//! What Bitwire calls itself to peers and trackers (FEATURES F-2.10
//! "Peer identity"), built from the crate's version at build time.

/// The peer id's first 8 bytes for this build, as `-BV0300-` for 0.3.0;
/// libtorrent adds 12 random characters, drawn for each connection to a
/// peer.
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
/// then `A`–`Z`), `Z` for any non-empty pre-release or `0` otherwise, and
/// `-` (P-26). `None` when a part is not a number from 0 to 35.
pub const fn peer_id_prefix(version: &str) -> Option<[u8; 8]> {
    let bytes = version.as_bytes();
    let Some((major, end)) = part(bytes, 0, Some(b'.')) else {
        return None;
    };
    let Some((minor, end)) = part(bytes, end + 1, Some(b'.')) else {
        return None;
    };
    let Some((patch, end)) = part(bytes, end + 1, None) else {
        return None;
    };
    let Some(release) = release(bytes, end) else {
        return None;
    };
    Some([b'-', b'B', b'V', major, minor, patch, release, b'-'])
}

/// The character of the number at `start`, and where it ends: at
/// `separator`, or for the last part at the end, `-` or `+`.
const fn part(bytes: &[u8], start: usize, separator: Option<u8>) -> Option<(u8, usize)> {
    let mut end = start;
    let mut value: u32 = 0;
    while end < bytes.len() && bytes[end].is_ascii_digit() && value <= 35 {
        value = value * 10 + (bytes[end] - b'0') as u32;
        end += 1;
    }
    let is_ended = match separator {
        Some(separator) => end < bytes.len() && bytes[end] == separator,
        None => end == bytes.len() || bytes[end] == b'-' || bytes[end] == b'+',
    };
    match digit(value) {
        Some(character) if is_ended && end > start => Some((character, end)),
        _ => None,
    }
}

/// `Z` when a non-empty pre-release follows the patch part at `end`, `0`
/// when nothing or only build metadata does.
const fn release(bytes: &[u8], end: usize) -> Option<u8> {
    if end == bytes.len() || bytes[end] == b'+' {
        return Some(b'0');
    }
    let is_pre_release = end + 1 < bytes.len() && bytes[end + 1] != b'+';
    match is_pre_release {
        true => Some(b'Z'),
        false => None,
    }
}

/// One version part as libtorrent's `decode_digit` reads it.
const fn digit(value: u32) -> Option<u8> {
    match value {
        0..=9 => Some(b'0' + value as u8),
        10..=35 => Some(b'A' + (value - 10) as u8),
        _ => None,
    }
}
