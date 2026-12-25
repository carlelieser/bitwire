/// A drive letter, `A` to `Z`, whatever case it was written in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DriveLetter(char);

impl DriveLetter {
    /// The drive `letter` names, if it is an ASCII letter.
    pub fn new(letter: char) -> Option<Self> {
        letter
            .is_ascii_alphabetic()
            .then(|| Self(letter.to_ascii_uppercase()))
    }

    /// The letter, upper case.
    pub fn as_char(self) -> char {
        self.0
    }
}

/// Where a drive's files are, as the system tells it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriveKind {
    /// On this machine: a fixed, removable, optical, or RAM disk.
    Local,
    /// On another machine: a mapped network drive.
    Remote,
    /// Not known: no such drive, or one the system cannot name.
    Unknown,
}

/// What the system says about its drive letters (ARCHITECTURE §6), so a
/// file on a mapped network drive is never opened as a local one (#464).
pub trait DrivesPort: Send + Sync {
    /// Where `drive`'s files are. A system without drive letters has none
    /// on another machine, and says `Local`.
    fn kind(&self, drive: DriveLetter) -> DriveKind;
}
