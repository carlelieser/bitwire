//! The adapter never opens a path; moving, renaming, and deleting files are
//! the core's.

mod hash;
mod job;
mod layout;
mod worker;

pub use job::{Completions, DiskDone, DiskJob, PieceHashes};
pub use layout::{Layout, Region, Target};
pub use worker::{DiskQueue, DiskWorker, worker};
