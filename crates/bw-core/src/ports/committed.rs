//! What a [`StatePort::commit`](super::StatePort::commit) that stored its
//! writes reports beside them.

use super::StorageErrorKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Committed {
    pub checkpoint: Checkpoint,
}

impl Committed {
    /// A commit that ran no checkpoint, as one that erases nothing, or any
    /// commit of a store that keeps no log.
    pub const fn without_checkpoint() -> Self {
        Self {
            checkpoint: Checkpoint::NotNeeded,
        }
    }
}

/// What became of the checkpoint a commit runs once it has erased a
/// sealed request context (ARCHITECTURE §8.1). None of them fails the
/// commit: its writes are stored, and the scrub stays owed until the
/// engine's scrub settles it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Checkpoint {
    /// The commit erased nothing, so it ran none.
    NotNeeded,
    /// The write-ahead log was emptied.
    Done,
    /// Another reader held the log, so frames were left in it.
    Busy,
    /// The checkpoint failed on disk.
    Failed(StorageErrorKind),
}
