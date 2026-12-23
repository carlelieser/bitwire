use std::path::{Path, PathBuf};

use xtask::test_time::check;

fn path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(relative)
}

#[test]
fn repository_test_code_never_waits_on_real_time() {
    let findings = check(&path("..")).expect("scan the repository");

    assert_eq!(findings, []);
}

#[test]
fn real_sleeps_clock_reads_and_unpaused_timers_are_found() {
    let findings = check(&path("tests/fixtures/real-time")).expect("scan the fixture");

    let found: Vec<(PathBuf, usize)> = findings
        .into_iter()
        .map(|finding| (finding.path, finding.line))
        .collect();
    let real = PathBuf::from("crates/demo/tests/real.rs");
    let expected = [
        (PathBuf::from("crates/demo/src/lib.rs"), 10),
        (real.clone(), 5),
        (real.clone(), 6),
        (real, 8),
    ];
    assert_eq!(found, expected);
}

#[test]
fn settling_by_a_yield_and_a_clock_moved_on_threads_are_found() {
    let findings = check(&path("tests/fixtures/settling")).expect("scan the fixture");

    let found: Vec<(PathBuf, usize)> = findings
        .into_iter()
        .map(|finding| (finding.path, finding.line))
        .collect();
    let settles = PathBuf::from("crates/demo/tests/settles.rs");
    assert_eq!(found, [(settles.clone(), 7), (settles, 8)]);
}
