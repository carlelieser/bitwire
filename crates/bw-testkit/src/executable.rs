//! Programs a test writes and then runs. A file this process opens for
//! writing is held open by any child another test forks at that moment,
//! until that child execs, and running the file then fails with ETXTBSY.
//! On Unix a child process writes it, so this process never opens it.

use std::path::Path;

/// Writes `text` to `path`, runnable by its owner.
pub fn write_executable(path: &Path, text: &str) {
    #[cfg(unix)]
    run_sh(
        "printf '%s' \"$1\" > \"$0\" && chmod 755 \"$0\"",
        [path.as_os_str(), text.as_ref()],
    );
    #[cfg(not(unix))]
    std::fs::write(path, text).unwrap_or_else(|error| panic!("write {}: {error}", path.display()));
}

/// Copies the program at `from` to `to`, runnable by its owner.
pub fn copy_executable(from: &Path, to: &Path) {
    #[cfg(unix)]
    run_sh(
        "cp \"$0\" \"$1\" && chmod 755 \"$1\"",
        [from.as_os_str(), to.as_os_str()],
    );
    #[cfg(not(unix))]
    std::fs::copy(from, to).unwrap_or_else(|error| panic!("copy {}: {error}", from.display()));
}

/// The name a test binary knows `test` by, given `module_path!()` where the
/// test is defined: a test runs itself by that name wherever its file sits.
pub fn test_name(module: &str, test: &str) -> String {
    match module.split_once("::") {
        Some((_, inner)) => format!("{inner}::{test}"),
        None => test.to_owned(),
    }
}

#[cfg(unix)]
fn run_sh(script: &str, args: [&std::ffi::OsStr; 2]) {
    let status = std::process::Command::new("sh")
        .arg("-c")
        .arg(script)
        .args(args)
        .status()
        .expect("spawn sh");
    assert!(status.success(), "sh -c {script:?} {args:?}: {status}");
}
