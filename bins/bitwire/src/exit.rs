//! How `bitwire` ends (FEATURES F-5.2).

pub const SUCCESS: u8 = 0;
pub const FAILURE: u8 = 1;
pub const USAGE: u8 = 2;
pub const ENGINE_UNAVAILABLE: u8 = 3;
/// A download that failed its checksum.
pub const CHECKSUM: u8 = 4;
/// The person ended the command with Ctrl-C.
pub const INTERRUPTED: u8 = 130;

/// What ended a command that did not succeed, one per row of the mapping
/// to an exit status (ARCHITECTURE §10.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    /// A value or reference the engine refuses.
    Refused,
    /// A connection lost, not answered, or refused at the hello.
    Unreachable,
    /// A download that failed its checksum at completion.
    ChecksumMismatch,
    /// Ctrl-C.
    Interrupted,
    /// Any other typed engine error.
    Other,
}

/// The exit status of each way a command ends: the single mapping.
pub fn status(ended: Ended) -> u8 {
    match ended {
        Ended::Refused => USAGE,
        Ended::Unreachable => ENGINE_UNAVAILABLE,
        Ended::ChecksumMismatch => CHECKSUM,
        Ended::Interrupted => INTERRUPTED,
        Ended::Other => FAILURE,
    }
}
