//! The arguments `xtask fuzz` gives cargo-fuzz: the pinned
//! toolchain in `fuzz/rust-toolchain.toml` decides the toolchain, so no
//! `+nightly` goes on the command line, and `--locked` keeps a new
//! fuzz-only dependency from re-resolving the lock silently.

use std::path::Path;

use xtask::fuzzing::fuzz_args;

#[test]
fn the_fuzz_command_has_no_nightly_and_is_locked() {
    let args = fuzz_args("locator", 60, Path::new("corpus"), Path::new("seeds"));

    assert!(!args.contains(&"+nightly".to_owned()), "{args:?}");
    assert!(args.contains(&"--locked".to_owned()), "{args:?}");
}

#[test]
fn the_fuzz_command_runs_the_target_on_the_host_with_its_folders_before_the_flags() {
    let args = fuzz_args("locator", 60, Path::new("corpus"), Path::new("seeds"));

    assert_eq!(
        args,
        vec![
            "fuzz",
            "run",
            "--locked",
            "--target",
            env!("XTASK_HOST"),
            "locator",
            "corpus",
            "seeds",
            "--",
            "-max_total_time=60",
        ]
    );
}