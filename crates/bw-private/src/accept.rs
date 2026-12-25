//! The engine's acceptance of the data folder: the one rule `bitwired`'s
//! start and every client that writes there go by (#553). A client reads a
//! folder the engine would still repair, but writes only in one it would
//! keep as it is.

use crate::{Refusal, Verdict};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accepted {
    /// This start made it, and it read back owner-only.
    Made,
    /// It was there, owner-only: used as it is, and the only one a client
    /// writes in.
    Kept,
    /// It was there, the user's, and open only to others' reads: the
    /// engine's start makes it owner-only and reads it back. A client never
    /// repairs it, and writes nothing in it until then.
    ToRepair,
}

/// Another user's folder is refused, and so is one others could write in
/// (what it holds may be theirs). One just made that reads back open, or one
/// with no owner, is on a volume that keeps nothing.
pub fn accept(verdict: Verdict, is_new: bool) -> Result<Accepted, Refusal> {
    match (verdict, is_new) {
        (Verdict::Refuse, _) => Err(Refusal::ForeignOwner),
        (Verdict::Changeable, false) => Err(Refusal::OthersCanChange),
        (Verdict::Unkept | Verdict::Repair | Verdict::Changeable, true) | (Verdict::Unkept, false) => {
            Err(Refusal::NotKept)
        }
        (Verdict::Leave, true) => Ok(Accepted::Made),
        (Verdict::Leave, false) => Ok(Accepted::Kept),
        (Verdict::Repair, false) => Ok(Accepted::ToRepair),
    }
}
