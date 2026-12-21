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

#[cfg(all(test, unix))]
mod tests {
    use std::fs::File;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    use super::*;

    const CHURNERS: usize = 4;
    const LOOKING: Duration = Duration::from_secs(3);

    fn churn(path: &Path, is_done: &AtomicBool) {
        let file = File::create(path).expect("other lock file");
        while !is_done.load(Ordering::Relaxed) {
            file.lock().expect("other lock");
            file.unlock().expect("other unlock");
        }
    }

    #[test]
    fn a_held_lock_is_found_while_other_locks_come_and_go() {
        let dir = tempfile::tempdir().expect("temp dir");
        let lock = dir.path().join("engine.lock");
        let held = File::create(&lock).expect("lock file");
        held.try_lock().expect("lock");
        let engine = std::env::current_exe().expect("this test binary");
        let is_done = AtomicBool::new(false);

        let (looks, misses) = std::thread::scope(|scope| {
            for index in 0..CHURNERS {
                let (path, is_done) = (dir.path().join(format!("other{index}")), &is_done);
                scope.spawn(move || churn(&path, is_done));
            }
            let (mut looks, mut misses) = (0, 0);
            let deadline = Instant::now() + LOOKING;
            while Instant::now() < deadline {
                looks += 1;
                misses += usize::from(find(&lock, &engine).expect("find").is_empty());
            }
            is_done.store(true, Ordering::Relaxed);
            (looks, misses)
        });

        assert_eq!(misses, 0, "the holder was missed {misses} times in {looks} looks");
    }
}
