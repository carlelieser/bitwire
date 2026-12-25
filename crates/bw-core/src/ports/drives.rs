#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DriveLetter(char);

impl DriveLetter {
    pub fn new(letter: char) -> Option<Self> {
        letter
            .is_ascii_alphabetic()
            .then(|| Self(letter.to_ascii_uppercase()))
    }

    pub fn as_char(self) -> char {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriveKind {
    Local,
    Remote,
    Unknown,
}

/// So a file on a mapped network drive is never opened as a local one.
pub trait DrivesPort: Send + Sync {
    /// A system without drive letters says `Local`.
    fn kind(&self, drive: DriveLetter) -> DriveKind;
}
