use super::StorageErrorKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Committed {
    pub checkpoint: Checkpoint,
}

impl Committed {
    pub const fn without_checkpoint() -> Self {
        Self {
            checkpoint: Checkpoint::NotNeeded,
        }
    }
}

/// None of these fails the commit: the scrub stays owed until the engine
/// settles it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Checkpoint {
    NotNeeded,
    Done,
    /// Another reader held the log, so frames were left in it.
    Busy,
    Failed(StorageErrorKind),
}
