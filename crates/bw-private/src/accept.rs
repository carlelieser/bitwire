//! One rule for `bitwired`'s start and every client (#553): a client writes
//! only in a folder the engine would keep as it is, never one it would repair.

use crate::{Refusal, Verdict};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accepted {
    Made,
    Kept,
    ToRepair,
}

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
