use std::collections::HashMap;

use bw_core::ports::{DriveKind, DriveLetter, DrivesPort};

/// Drive letters as a test sets them: a letter it has not set is
/// `Local`, so a test's own folders stay on this machine.
#[derive(Debug, Default)]
pub struct FakeDrives {
    kinds: HashMap<DriveLetter, DriveKind>,
}

impl FakeDrives {
    /// These drives, with `letter` set to `kind`.
    #[must_use]
    pub fn with(mut self, letter: char, kind: DriveKind) -> Self {
        let drive = DriveLetter::new(letter).expect("a drive letter");
        self.kinds.insert(drive, kind);
        self
    }
}

impl DrivesPort for FakeDrives {
    fn kind(&self, drive: DriveLetter) -> DriveKind {
        self.kinds.get(&drive).copied().unwrap_or(DriveKind::Local)
    }
}
