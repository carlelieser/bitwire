//! How `bitwire` ends (FEATURES F-5.2).

pub const SUCCESS: u8 = 0;
pub const FAILURE: u8 = 1;
pub const USAGE: u8 = 2;
pub const ENGINE_UNAVAILABLE: u8 = 3;
/// A download that failed its checksum.
pub const CHECKSUM: u8 = 4;
/// The person ended the command with Ctrl-C.
pub const INTERRUPTED: u8 = 130;
