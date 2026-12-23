//! The storage side of libtorrent's `disk_interface` (ARCHITECTURE §6.3,
//! "Storage"): libtorrent's reads, writes, and hash jobs become calls on
//! the part handles the core prepared, through its `StoragePort`. The
//! adapter never opens a path; moving, renaming, and deleting files are
//! the core's and are refused on libtorrent's side.

mod hash;
mod job;
mod layout;
mod worker;

pub use job::{Completions, DiskDone, DiskJob, PieceHashes};
pub use layout::{Layout, Region, Target};
pub use worker::{DiskQueue, DiskWorker, is_stopped, stopped, worker};
