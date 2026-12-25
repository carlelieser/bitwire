pub const SUCCESS: u8 = 0;
pub const FAILURE: u8 = 1;
pub const USAGE: u8 = 2;
pub const ENGINE_UNAVAILABLE: u8 = 3;
pub const CHECKSUM: u8 = 4;
pub const INTERRUPTED: u8 = 130;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    Refused,
    Unreachable,
    ChecksumMismatch,
    Interrupted,
    Other,
}

/// The single mapping from how a command ends to its exit status.
pub fn status(ended: Ended) -> u8 {
    match ended {
        Ended::Refused => USAGE,
        Ended::Unreachable => ENGINE_UNAVAILABLE,
        Ended::ChecksumMismatch => CHECKSUM,
        Ended::Interrupted => INTERRUPTED,
        Ended::Other => FAILURE,
    }
}
