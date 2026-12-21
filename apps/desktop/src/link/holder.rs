//! The process holding a data folder's `engine.lock`. The file holds no
//! process id, so the operating system says who has it: on Linux the locks
//! each descriptor lists in `/proc`, on macOS the file's descriptors marked
//! as locked, on Windows the processes running the engine binary that have
//! the file open.

use std::io;
use std::path::Path;

#[cfg_attr(target_os = "linux", path = "holder/linux.rs")]
#[cfg_attr(target_os = "macos", path = "holder/macos.rs")]
#[cfg_attr(windows, path = "holder/windows.rs")]
mod platform;

pub use platform::Holder;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    /// SIGTERM; `TerminateProcess` on Windows, which has nothing gentler.
    Terminate,
    /// SIGKILL; `TerminateProcess` on Windows.
    Kill,
}

/// Every process that holds `lock`, this one included. On Windows, only
/// those running a program named as `engine` is.
pub fn find(lock: &Path, engine: &Path) -> io::Result<Vec<Holder>> {
    match std::fs::metadata(lock) {
        Ok(_) => platform::find(lock, engine),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}
