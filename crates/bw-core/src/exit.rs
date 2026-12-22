//! How `bitwired` ends when it refuses to start, so the shell can tell why
//! without reading what it printed.

/// Another engine holds the data folder.
pub const ALREADY_RUNNING: u8 = 3;
/// The database was written by a newer engine. `EX_DATAERR` of `sysexits.h`.
pub const NEWER_DATABASE: u8 = 65;
/// A settings layer holds a value the engine refuses (ARCHITECTURE §12.4).
/// `EX_CONFIG` of `sysexits.h`; it is not `bitwire`'s `4`, checksum mismatch.
pub const INVALID_SETTINGS: u8 = 78;
/// The managed policy cannot be read or holds a value the engine refuses
/// (ARCHITECTURE §12.4). Not a `sysexits.h` code; it follows `EX_CONFIG`, as
/// the person to act is an administrator, not the user.
pub const INVALID_POLICY: u8 = 79;
