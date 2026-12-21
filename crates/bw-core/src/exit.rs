//! How `bitwired` ends when it refuses to start, so the shell can tell why
//! without reading what it printed.

/// Another engine holds the data folder.
pub const ALREADY_RUNNING: u8 = 3;
/// A settings layer holds a value the engine refuses (ARCHITECTURE §12.4).
/// `EX_CONFIG` of `sysexits.h`; it is not `bitwire`'s `4`, checksum mismatch.
pub const INVALID_SETTINGS: u8 = 78;
