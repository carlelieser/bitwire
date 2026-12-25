//! The binaries a run measures: where a build left them, and whether they
//! are older than the source they are said to be built from.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// What a build of the engine or the bench server reads, for
/// [`newest_source_commit`].
const SOURCES: &[&str] = &["crates", "bins", "Cargo.toml", "Cargo.lock"];

/// The folder a release build writes to: `target_dir` (the value of
/// `CARGO_TARGET_DIR`, relative to `root` if it is) or `root/target`.
pub fn release_dir(root: &Path, target_dir: Option<&OsStr>) -> PathBuf {
    let target = target_dir.map_or_else(|| root.join("target"), |dir| root.join(dir));
    target.join("release")
}

/// The words for a binary built at `built` from a tree whose source last
/// changed at `changed`, or `None` if it is as new as the source.
pub fn stale(binary: &Path, built: SystemTime, changed: SystemTime) -> Option<String> {
    let behind = changed.duration_since(built).ok().filter(|gap| !gap.is_zero())?;
    Some(format!(
        "{} was built {} s before the newest commit that changed source; \
         rebuild it (bench/README.md)",
        binary.display(),
        behind.as_secs()
    ))
}

/// When the newest commit that touched a build input was made.
pub fn newest_source_commit(root: &Path) -> Result<SystemTime, String> {
    let output = Command::new("git")
        .args(["log", "-1", "--format=%ct", "--"])
        .args(SOURCES)
        .current_dir(root)
        .output()
        .map_err(|error| format!("run git log: {error}"))?;
    let text = String::from_utf8_lossy(&output.stdout);
    let seconds: u64 = text
        .trim()
        .parse()
        .map_err(|_| format!("git log gave no commit time ({}): {text:?}", output.status))?;
    Ok(UNIX_EPOCH + Duration::from_secs(seconds))
}

/// `binary`'s staleness against the source in `root`: an error if it is
/// missing, and `Some(why)` if it is older than the source.
pub fn check(binary: &Path, root: &Path) -> Result<Option<String>, String> {
    let built = std::fs::metadata(binary)
        .and_then(|meta| meta.modified())
        .map_err(|error| {
            format!(
                "{} is not built ({error}); see cargo xtask bench --help",
                binary.display()
            )
        })?;
    Ok(stale(binary, built, newest_source_commit(root)?))
}
